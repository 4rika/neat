#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW, GetWindowThreadProcessId,
    SetForegroundWindow, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, GUITHREADINFO, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

#[cfg(windows)]
pub fn init_warm_overlay(hwnd: isize) {
    let hwnd = hwnd as HWND;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        // Strip WS_EX_APPWINDOW and set WS_EX_TOOLWINDOW so Alt+Tab never shows this overlay.
        let next = (ex & !WS_EX_APPWINDOW)
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_TRANSPARENT;
        SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
    }
}

/// Toggle WS_EX_TRANSPARENT directly so WS_EX_NOACTIVATE / WS_EX_TOOLWINDOW stay intact.
#[cfg(windows)]
pub fn set_click_through(hwnd: isize, transparent: bool) {
    let hwnd = hwnd as HWND;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut next =
            (ex & !WS_EX_APPWINDOW) | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if transparent {
            next |= WS_EX_TRANSPARENT;
        } else {
            next &= !WS_EX_TRANSPARENT;
        }
        if next != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// Temporarily allow keyboard focus on the overlay (for typing into Ask AI) without showing in Alt+Tab.
#[cfg(windows)]
pub fn set_activatable(hwnd: isize, activatable: bool) {
    let hwnd = hwnd as HWND;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut next =
            (ex & !WS_EX_APPWINDOW & !WS_EX_TRANSPARENT) | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if activatable {
            next &= !WS_EX_NOACTIVATE;
        } else {
            next |= WS_EX_NOACTIVATE;
        }
        if next != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
            );
        }
        if activatable {
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(windows)]
thread_local! {
    static UIA_INSTANCE: std::cell::RefCell<Option<windows::Win32::UI::Accessibility::IUIAutomation>> =
        const { std::cell::RefCell::new(None) };
}

/// Initialize COM and a reusable IUIAutomation instance on the worker thread once.
#[cfg(windows)]
pub fn init_caret_thread() {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            UIA_INSTANCE.with(|slot| *slot.borrow_mut() = Some(uia));
        }
    }
}

/// Returns `(caret_x, caret_top, caret_height)` in physical screen pixels.
/// Tries: 1) Win32 GetGUIThreadInfo, 2) MSAA OBJID_CARET (Chrome/Electron/Office),
/// 3) UI Automation TextPattern2/Selection (Win11 Notepad/WinUI), 4) mouse cursor fallback.
#[cfg(windows)]
pub fn get_caret_or_cursor_rect() -> (i32, i32, i32) {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let mut info: GUITHREADINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            let has_gui = GetGUIThreadInfo(tid, &mut info) != 0;

            // 1. Classic Win32 caret
            if has_gui && !info.hwndCaret.is_null() {
                let mut pt = POINT {
                    x: info.rcCaret.left,
                    y: info.rcCaret.top,
                };
                if ClientToScreen(info.hwndCaret, &mut pt) != 0 && (pt.x != 0 || pt.y != 0) {
                    let h = (info.rcCaret.bottom - info.rcCaret.top).clamp(16, 48);
                    return (pt.x, pt.y, h);
                }
            }

            // 2. MSAA OBJID_CARET (Chrome, Edge, Electron/VS Code/Discord, Word)
            let focus_hwnd = if has_gui && !info.hwndFocus.is_null() {
                info.hwndFocus
            } else {
                fg
            };
            if let Some(rect) = caret_from_msaa(focus_hwnd) {
                return rect;
            }
            if focus_hwnd != fg {
                if let Some(rect) = caret_from_msaa(fg) {
                    return rect;
                }
            }

            // 3. Windows UI Automation (Win11 Notepad, modern WinUI/Edge/Chrome textboxes)
            if let Some(rect) = caret_from_uia() {
                return rect;
            }
        }

        // 4. Last-resort fallback: mouse cursor
        let mut cur = POINT { x: 200, y: 200 };
        GetCursorPos(&mut cur);
        (cur.x, cur.y, 20)
    }
}

#[cfg(windows)]
fn caret_from_msaa(hwnd: HWND) -> Option<(i32, i32, i32)> {
    use windows::core::Interface;
    use windows::Win32::Foundation::HWND as WinHWND;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
    use windows::Win32::UI::WindowsAndMessaging::{CHILDID_SELF, OBJID_CARET};

    unsafe {
        let mut raw: *mut core::ffi::c_void = std::ptr::null_mut();
        let hr = AccessibleObjectFromWindow(
            WinHWND(hwnd),
            OBJID_CARET.0 as u32,
            &IAccessible::IID,
            &mut raw,
        );
        if hr.is_err() || raw.is_null() {
            return None;
        }
        let acc = IAccessible::from_raw(raw);
        let mut x = 0i32;
        let mut y = 0i32;
        let mut w = 0i32;
        let mut h = 0i32;
        let child = VARIANT::from(CHILDID_SELF as i32);
        if acc.accLocation(&mut x, &mut y, &mut w, &mut h, &child).is_ok()
            && (x != 0 || y != 0)
            && h > 0
            && h < 120
        {
            return Some((x, y, h.clamp(16, 48)));
        }
        None
    }
}

#[cfg(windows)]
fn caret_from_uia() -> Option<(i32, i32, i32)> {
    use windows::Win32::UI::Accessibility::{
        IUIAutomationTextPattern, IUIAutomationTextPattern2, UIA_TextPattern2Id, UIA_TextPatternId,
    };

    UIA_INSTANCE.with(|slot| {
        let borrow = slot.borrow();
        let uia = borrow.as_ref()?;
        unsafe {
            let elem = uia.GetFocusedElement().ok()?;

            // Prefer TextPattern2::GetCaretRange
            if let Ok(tp2) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
                let mut is_active = windows::core::BOOL(0);
                if let Ok(range) = tp2.GetCaretRange(&mut is_active) {
                    if let Ok(sa) = range.GetBoundingRectangles() {
                        if let Some(r) = first_rect_from_safearray(sa) {
                            return Some(r);
                        }
                    }
                }
            }

            // Fallback to TextPattern::GetSelection
            if let Ok(tp) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                if let Ok(sel) = tp.GetSelection() {
                    if sel.Length().unwrap_or(0) > 0 {
                        if let Ok(range) = sel.GetElement(0) {
                            if let Ok(sa) = range.GetBoundingRectangles() {
                                if let Some(r) = first_rect_from_safearray(sa) {
                                    return Some(r);
                                }
                            }
                        }
                    }
                }
            }
            None
        }
    })
}

#[cfg(windows)]
unsafe fn first_rect_from_safearray(
    sa: *mut windows::Win32::System::Com::SAFEARRAY,
) -> Option<(i32, i32, i32)> {
    use windows::Win32::System::Ole::{
        SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayLock, SafeArrayUnlock,
    };

    if sa.is_null() {
        return None;
    }
    let lb = SafeArrayGetLBound(sa, 1).ok()?;
    let ub = SafeArrayGetUBound(sa, 1).ok()?;
    let count = ub - lb + 1;
    let mut out = None;
    if count >= 4 && SafeArrayLock(sa).is_ok() {
        let ptr = (*sa).pvData as *const f64;
        if !ptr.is_null() {
            let left = *ptr;
            let top = *ptr.add(1);
            let height = *ptr.add(3);
            if (left != 0.0 || top != 0.0) && height > 0.0 && height < 120.0 {
                out = Some((left.round() as i32, top.round() as i32, (height.round() as i32).clamp(16, 48)));
            }
        }
        let _ = SafeArrayUnlock(sa);
    }
    let _ = SafeArrayDestroy(sa);
    out
}

/// Place the warm overlay snugly above `(anchor_x, anchor_y)`, DPI-scaled and monitor-clamped.
#[cfg(windows)]
pub fn position_overlay(
    hwnd: isize,
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
    logical_w: i32,
    logical_h: i32,
    word_chars: usize,
) {
    use windows::Win32::Foundation::HWND as WinHWND;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    let hwnd_sys = hwnd as HWND;
    unsafe {
        let dpi = GetDpiForWindow(WinHWND(hwnd_sys));
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let width = (logical_w as f32 * scale).round() as i32;
        let height = (logical_h as f32 * scale).round() as i32;

        let pt = POINT {
            x: anchor_x,
            y: anchor_y,
        };
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let work = if GetMonitorInfoW(mon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        };

        // Shift slightly left over the word being typed so the pill sits right above it.
        let word_shift = ((word_chars.min(12) as f32) * 7.5 * scale).round() as i32;
        let gap = (3.0 * scale).round() as i32;

        let mut x = anchor_x - word_shift - (6.0 * scale).round() as i32;
        let mut y = anchor_y - height - gap;
        if y < work.top + 4 {
            // Drop snugly just below the current line if near top of screen.
            y = anchor_y + caret_h + gap;
        }
        if x + width > work.right - 6 {
            x = work.right - width - 6;
        }
        if x < work.left + 6 {
            x = work.left + 6;
        }
        if y + height > work.bottom - 6 {
            y = work.bottom - height - 6;
        }

        SetWindowPos(
            hwnd_sys,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
pub fn init_warm_overlay(_hwnd: isize) {}
#[cfg(not(windows))]
pub fn set_click_through(_hwnd: isize, _transparent: bool) {}
#[cfg(not(windows))]
pub fn set_activatable(_hwnd: isize, _activatable: bool) {}
#[cfg(not(windows))]
pub fn init_caret_thread() {}
#[cfg(not(windows))]
pub fn get_caret_or_cursor_rect() -> (i32, i32, i32) { (200, 200, 20) }
#[cfg(not(windows))]
pub fn position_overlay(_hwnd: isize, _ax: i32, _ay: i32, _ch: i32, _w: i32, _h: i32, _wc: usize) {}
