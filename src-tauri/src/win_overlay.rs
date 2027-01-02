#[cfg(windows)]
use windows_sys::Win32::Foundation::POINT;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsHungAppWindow,
    GUITHREADINFO,
};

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
        if let Ok(uia) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        {
            UIA_INSTANCE.with(|slot| *slot.borrow_mut() = Some(uia));
        }
    }
}

/// Returns `Some((caret_x, caret_top, caret_height))` when a real text caret is found.
/// Never falls back to the mouse cursor so callers can distinguish real carets from fallbacks.
#[cfg(windows)]
pub fn get_caret_rect() -> Option<(i32, i32, i32)> {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_null() && IsHungAppWindow(fg) == 0 {
            let tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let mut info: GUITHREADINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            let has_gui = GetGUIThreadInfo(tid, &mut info) != 0;

            if has_gui && !info.hwndCaret.is_null() {
                let mut pt = POINT {
                    x: info.rcCaret.left,
                    y: info.rcCaret.top,
                };
                if ClientToScreen(info.hwndCaret, &mut pt) != 0 && (pt.x != 0 || pt.y != 0) {
                    let h = (info.rcCaret.bottom - info.rcCaret.top).clamp(16, 48);
                    return Some((pt.x, pt.y, h));
                }
            }

            let focus_hwnd = if has_gui && !info.hwndFocus.is_null() {
                info.hwndFocus
            } else {
                fg
            };
            if let Some(rect) = caret_from_msaa(focus_hwnd) {
                return Some(rect);
            }
            if focus_hwnd != fg {
                if let Some(rect) = caret_from_msaa(fg) {
                    return Some(rect);
                }
            }

            if let Some(rect) = caret_from_uia() {
                return Some(rect);
            }
        }
        None
    }
}

#[cfg(windows)]
pub fn get_cursor_rect() -> (i32, i32, i32) {
    unsafe {
        let mut cur = POINT { x: 200, y: 200 };
        GetCursorPos(&mut cur);
        (cur.x, cur.y, 20)
    }
}

#[cfg(windows)]
pub fn fg_hwnd() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

/// Returns `(caret_x, caret_top, caret_height)` in physical screen pixels, falling back to cursor.
#[cfg(windows)]
pub fn get_caret_or_cursor_rect() -> (i32, i32, i32) {
    get_caret_rect().unwrap_or_else(get_cursor_rect)
}

#[cfg(windows)]
fn caret_from_msaa(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<(i32, i32, i32)> {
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
        IUIAutomationTextPattern, IUIAutomationTextPattern2, TextUnit_Character,
        UIA_TextPattern2Id, UIA_TextPatternId,
    };

    UIA_INSTANCE.with(|slot| {
        let borrow = slot.borrow();
        let uia = borrow.as_ref()?;
        unsafe {
            let elem = uia.GetFocusedElement().ok()?;

            if let Ok(tp2) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            {
                let mut is_active = windows::core::BOOL(0);
                if let Ok(range) = tp2.GetCaretRange(&mut is_active) {
                    if let Ok(sa) = range.GetBoundingRectangles() {
                        if let Some(r) = first_rect_from_safearray(sa) {
                            return Some(r);
                        }
                    }
                    if let Ok(cloned) = range.Clone() {
                        if cloned.ExpandToEnclosingUnit(TextUnit_Character).is_ok() {
                            if let Ok(sa) = cloned.GetBoundingRectangles() {
                                if let Some(r) = first_rect_from_safearray(sa) {
                                    return Some(r);
                                }
                            }
                        }
                    }
                }
            }

            if let Ok(tp) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                if let Ok(sel) = tp.GetSelection() {
                    if sel.Length().unwrap_or(0) > 0 {
                        if let Ok(range) = sel.GetElement(0) {
                            if let Ok(sa) = range.GetBoundingRectangles() {
                                if let Some(r) = first_rect_from_safearray(sa) {
                                    return Some(r);
                                }
                            }
                            if let Ok(cloned) = range.Clone() {
                                if cloned.ExpandToEnclosingUnit(TextUnit_Character).is_ok() {
                                    if let Ok(sa) = cloned.GetBoundingRectangles() {
                                        if let Some(r) = first_rect_from_safearray(sa) {
                                            return Some(r);
                                        }
                                    }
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
                out = Some((
                    left.round() as i32,
                    top.round() as i32,
                    (height.round() as i32).clamp(16, 48),
                ));
            }
        }
        let _ = SafeArrayUnlock(sa);
    }
    let _ = SafeArrayDestroy(sa);
    out
}

#[cfg(not(windows))]
pub fn init_caret_thread() {}
#[cfg(not(windows))]
pub fn get_caret_rect() -> Option<(i32, i32, i32)> {
    None
}
#[cfg(not(windows))]
pub fn get_cursor_rect() -> (i32, i32, i32) {
    (200, 200, 20)
}
#[cfg(not(windows))]
pub fn fg_hwnd() -> isize {
    0
}
#[cfg(not(windows))]
pub fn get_caret_or_cursor_rect() -> (i32, i32, i32) {
    (200, 200, 20)
}
