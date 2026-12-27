#[cfg(windows)]
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, FillRect, InvalidateRect, RoundRect, SelectObject,
    SetBkMode, SetTextColor, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_MEDIUM,
    FW_NORMAL, FW_SEMIBOLD, HDC, PS_SOLID, SRCCOPY, TRANSPARENT,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, PostMessageW, RegisterClassExW,
    SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    SetWindowTextW, ShowWindow, TranslateMessage, CREATESTRUCTW, CS_DROPSHADOW, CS_HREDRAW,
    CS_VREDRAW, ES_AUTOHSCROLL, GWL_EXSTYLE, GWLP_USERDATA, GWLP_WNDPROC, HWND_TOPMOST, MSG,
    SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, WM_APP, WM_CHAR, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_USER, WNDCLASSEXW, WS_CHILD,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP,
};

#[derive(Debug, Clone)]
pub enum OverlayAction {
    AcceptSuggest { original: String, replacement: String },
    RunAi { mode: String, text: String, custom_prompt: Option<String> },
    ApplyText { hwnd: isize, text: String },
    Undo { hwnd: isize },
    OpenSettings,
    Dismiss,
}

#[derive(Debug, Clone)]
enum OverlayMode {
    Hidden,
    Suggest {
        original: String,
        candidates: Vec<String>,
        selected_idx: usize,
        anchor_x: i32,
        anchor_y: i32,
        caret_h: i32,
    },
    Select {
        text: String,
        hwnd: isize,
        anchor_x: i32,
        anchor_y: i32,
        caret_h: i32,
        active_mode: Option<String>,
        ask_open: bool,
        loading: bool,
        result: String,
        note: String,
        error: String,
        applied: bool,
    },
}

#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    bg: u32,
    well: u32,
    border: u32,
    hover: u32,
    text: u32,
    muted: u32,
    accent: u32,
    accent_hover: u32,
    on_accent: u32,
    danger: u32,
    badge_bg: u32,
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const PALETTE_LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xFF, 0xFF, 0xFF),
    well: rgb(0xF7, 0xF6, 0xF3),
    border: rgb(0xE2, 0xDF, 0xD9),
    hover: rgb(0xEF, 0xED, 0xE8),
    text: rgb(0x20, 0x1F, 0x1D),
    muted: rgb(0x62, 0x5F, 0x59),
    accent: rgb(0x0C, 0x6E, 0x50),
    accent_hover: rgb(0x09, 0x59, 0x40),
    on_accent: rgb(0xFF, 0xFF, 0xFF),
    danger: rgb(0xB4, 0x23, 0x23),
    badge_bg: rgb(0xEF, 0xED, 0xE8),
};

const PALETTE_DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x1F, 0x1F, 0x1D),
    well: rgb(0x16, 0x16, 0x15),
    border: rgb(0x34, 0x33, 0x2F),
    hover: rgb(0x2A, 0x29, 0x26),
    text: rgb(0xEB, 0xE9, 0xE4),
    muted: rgb(0x9F, 0x9B, 0x93),
    accent: rgb(0x54, 0xBA, 0x95),
    accent_hover: rgb(0x69, 0xC9, 0xA6),
    on_accent: rgb(0x0E, 0x1C, 0x16),
    danger: rgb(0xE5, 0x73, 0x73),
    badge_bg: rgb(0x2A, 0x29, 0x26),
};

#[derive(Debug, Clone)]
enum HitId {
    SuggestChip(usize),
    Action(String),
    AskGo,
    Close,
    Apply,
    Undo,
    OpenSettings,
}

#[derive(Clone)]
struct HitRect {
    rc: RECT,
    id: HitId,
}

struct OverlayInner {
    hwnd: isize,
    edit_hwnd: isize,
    theme: String,
    mode: OverlayMode,
    hits: Vec<HitRect>,
    hover_idx: Option<usize>,
    tracking_leave: bool,
    scale: f32,
    on_action: Box<dyn Fn(OverlayAction) + Send + Sync>,
    edit_bg_brush: isize,
    orig_edit_proc: isize,
}

#[cfg(windows)]
const WM_SYNC_STATE: u32 = WM_APP + 17;
#[cfg(windows)]
const WM_FOCUS_EDIT: u32 = WM_APP + 18;
#[cfg(windows)]
const WM_EDIT_SUBMIT: u32 = WM_USER + 42;
#[cfg(windows)]
const WM_EDIT_ESCAPE: u32 = WM_USER + 43;
#[cfg(windows)]
const ID_ASK_EDIT: isize = 2001;

#[cfg(windows)]
static STATE: OnceLock<Arc<Mutex<OverlayInner>>> = OnceLock::new();

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        dw_attribute: u32,
        pv_attribute: *const core::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[cfg(windows)]
fn is_system_dark() -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut core::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = -0x7FFF_FFFFi32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 1;
    let mut sz: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut core::ffi::c_void,
            &mut sz,
        )
    };
    rc == 0 && data == 0
}

#[cfg(windows)]
fn resolve_palette(theme: &str) -> Palette {
    match theme {
        "dark" => PALETTE_DARK,
        "light" => PALETTE_LIGHT,
        _ => {
            if is_system_dark() {
                PALETTE_DARK
            } else {
                PALETTE_LIGHT
            }
        }
    }
}

#[cfg(windows)]
fn apply_dwm_style(hwnd: HWND, p: Palette) {
    unsafe {
        let dark_val: i32 = if p.dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            20, // DWMWA_USE_IMMERSIVE_DARK_MODE
            &dark_val as *const i32 as *const _,
            4,
        );
        let round: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            &round as *const i32 as *const _,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            34, // DWMWA_BORDER_COLOR
            &p.border as *const u32 as *const _,
            4,
        );
    }
}

#[cfg(windows)]
fn make_font(px: i32, weight: i32) -> isize {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        ) as isize
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn measure_text(hdc: HDC, text: &str, max_w: i32, wrap: bool) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: max_w.max(10),
        bottom: 0,
    };
    let flags = DT_CALCRECT | DT_NOPREFIX | if wrap { DT_WORDBREAK } else { DT_SINGLELINE };
    unsafe {
        DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut rc, flags);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

#[cfg(windows)]
fn draw_round_box(hdc: HDC, rc: &RECT, radius: i32, fill: u32, stroke: u32) {
    unsafe {
        let br = CreateSolidBrush(fill);
        let pen = CreatePen(PS_SOLID, 1, stroke);
        let old_br = SelectObject(hdc, br);
        let old_pen = SelectObject(hdc, pen);
        RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        SelectObject(hdc, old_br);
        SelectObject(hdc, old_pen);
        DeleteObject(br);
        DeleteObject(pen);
    }
}

#[cfg(windows)]
fn draw_text(hdc: HDC, text: &str, rc: &RECT, color: u32, flags: u32) {
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut r = *rc;
    unsafe {
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT as i32);
        DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut r, flags | DT_NOPREFIX);
    }
}

#[cfg(windows)]
pub fn start_overlay<F>(initial_theme: String, on_action: F)
where
    F: Fn(OverlayAction) + Send + Sync + 'static,
{
    let inner = Arc::new(Mutex::new(OverlayInner {
        hwnd: 0,
        edit_hwnd: 0,
        theme: initial_theme,
        mode: OverlayMode::Hidden,
        hits: Vec::new(),
        hover_idx: None,
        tracking_leave: false,
        scale: 1.0,
        on_action: Box::new(on_action),
        edit_bg_brush: 0,
        orig_edit_proc: 0,
    }));
    let _ = STATE.set(inner);

    std::thread::spawn(run_overlay_thread);
}

#[cfg(windows)]
pub fn overlay_hwnd() -> isize {
    STATE
        .get()
        .and_then(|s| s.lock().ok())
        .map(|g| g.hwnd)
        .unwrap_or(0)
}

#[cfg(windows)]
pub fn set_theme(theme: &str) {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            g.theme = theme.to_string();
            g.hwnd
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn show_suggest(
    original: String,
    candidates: Vec<String>,
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
) {
    if candidates.is_empty() {
        hide();
        return;
    }
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            g.mode = OverlayMode::Suggest {
                original,
                candidates,
                selected_idx: 0,
                anchor_x,
                anchor_y,
                caret_h,
            };
            g.hover_idx = None;
            g.hwnd
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn set_suggest_index(idx: usize) {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            if let OverlayMode::Suggest {
                ref mut selected_idx,
                ..
            } = g.mode
            {
                *selected_idx = idx;
                g.hwnd
            } else {
                0
            }
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn show_select(text: String, hwnd_target: isize, anchor_x: i32, anchor_y: i32, caret_h: i32) {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            g.mode = OverlayMode::Select {
                text,
                hwnd: hwnd_target,
                anchor_x,
                anchor_y,
                caret_h,
                active_mode: None,
                ask_open: false,
                loading: false,
                result: String::new(),
                note: String::new(),
                error: String::new(),
                applied: false,
            };
            g.hover_idx = None;
            g.hwnd
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn set_ai_result(result: Result<(String, Option<String>), String>) {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            if let OverlayMode::Select {
                ref mut loading,
                result: ref mut res,
                ref mut note,
                ref mut error,
                ref mut applied,
                ..
            } = g.mode
            {
                *loading = false;
                *applied = false;
                match result {
                    Ok((text, n)) => {
                        *res = text;
                        *note = n.unwrap_or_default();
                        error.clear();
                    }
                    Err(e) => {
                        res.clear();
                        note.clear();
                        *error = e;
                    }
                }
                g.hwnd
            } else {
                0
            }
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn hide() {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            g.mode = OverlayMode::Hidden;
            g.hover_idx = None;
            g.hits.clear();
            g.hwnd
        };
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
fn run_overlay_thread() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW;

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = wide("NeatNativeOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
            lpfnWndProc: Some(overlay_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16), // IDC_ARROW
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            cls_name.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            0,
            0,
            100,
            40,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let edit_hwnd = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            100,
            24,
            hwnd,
            ID_ASK_EDIT as _,
            hinst,
            std::ptr::null(),
        );
        let orig_proc = if !edit_hwnd.is_null() {
            let p = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC);
            SetWindowLongPtrW(edit_hwnd, GWLP_USERDATA, hwnd as isize);
            SetWindowLongPtrW(
                edit_hwnd,
                GWLP_WNDPROC,
                ask_edit_subclass_proc as *const () as isize,
            );
            p
        } else {
            0
        };

        let dpi = {
            use windows::Win32::Foundation::HWND as WinHWND;
            use windows::Win32::UI::HiDpi::GetDpiForWindow;
            GetDpiForWindow(WinHWND(hwnd))
        };
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

        if let Some(st) = STATE.get() {
            if let Ok(mut g) = st.lock() {
                g.hwnd = hwnd as isize;
                g.edit_hwnd = edit_hwnd as isize;
                g.orig_edit_proc = orig_proc;
                g.scale = scale;
                let pal = resolve_palette(&g.theme);
                apply_dwm_style(hwnd, pal);
                g.edit_bg_brush = CreateSolidBrush(pal.well) as isize;
            }
        }

        // Keep edit font crisp & DPI-scaled.
        if !edit_hwnd.is_null() {
            let f = make_font((12.5 * scale).round() as i32, FW_NORMAL as i32);
            SendMessageW(edit_hwnd, 0x0030 /* WM_SETFONT */, f as usize, 1);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn ask_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
    if msg == WM_KEYDOWN {
        let vk = wparam as u16;
        if vk == VK_RETURN {
            PostMessageW(parent, WM_EDIT_SUBMIT, 0, 0);
            return 0;
        }
        if vk == VK_ESCAPE {
            PostMessageW(parent, WM_EDIT_ESCAPE, 0, 0);
            return 0;
        }
    }
    if msg == WM_CHAR && (wparam as u16 == VK_RETURN || wparam as u16 == VK_ESCAPE) {
        return 0;
    }
    let orig = STATE
        .get()
        .and_then(|s| s.lock().ok())
        .map(|g| g.orig_edit_proc)
        .unwrap_or(0);
    if orig != 0 {
        CallWindowProcW(Some(std::mem::transmute(orig)), hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

#[cfg(windows)]
fn set_window_activatable(hwnd: HWND, activatable: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE as i32) as u32;
        let mut next = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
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
    }
}

#[cfg(windows)]
fn get_edit_text(edit_hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(edit_hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = GetWindowTextW(edit_hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

#[cfg(windows)]
fn sync_and_layout(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC};

    let Some(st) = STATE.get() else { return };
    let (mode, theme, scale, edit_hwnd) = {
        let Ok(g) = st.lock() else { return };
        (g.mode.clone(), g.theme.clone(), g.scale, g.edit_hwnd as HWND)
    };

    let pal = resolve_palette(&theme);
    apply_dwm_style(hwnd, pal);
    if let Ok(mut g) = st.lock() {
        if g.edit_bg_brush != 0 {
            unsafe { DeleteObject(g.edit_bg_brush as _) };
        }
        g.edit_bg_brush = unsafe { CreateSolidBrush(pal.well) as isize };
    }

    let px = |v: f32| (v * scale).round() as i32;

    match mode {
        OverlayMode::Hidden => {
            unsafe {
                if !edit_hwnd.is_null() {
                    ShowWindow(edit_hwnd, SW_HIDE);
                    SetWindowTextW(edit_hwnd, wide("").as_ptr());
                }
                set_window_activatable(hwnd, false);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW,
                );
            }
        }
        OverlayMode::Suggest {
            ref original,
            ref candidates,
            selected_idx,
            anchor_x,
            anchor_y,
            caret_h,
        } => {
            unsafe {
                if !edit_hwnd.is_null() {
                    ShowWindow(edit_hwnd, SW_HIDE);
                }
                set_window_activatable(hwnd, false);

                let hdc = GetDC(hwnd);
                let f_chip = make_font(px(12.5), FW_MEDIUM as i32);
                let f_badge = make_font(px(10.0), FW_SEMIBOLD as i32);
                let old_f = SelectObject(hdc, f_chip as _);

                let pad_outer = px(5.0);
                let gap = px(4.0);
                let chip_h = px(28.0);
                let mut total_w = pad_outer * 2;
                let mut x = pad_outer;
                let mut hits = Vec::with_capacity(3);

                for (i, w) in candidates.iter().take(3).enumerate() {
                    SelectObject(hdc, f_chip as _);
                    let (tw, _) = measure_text(hdc, w, px(220.0), false);
                    let mut cw = tw + px(18.0);
                    if i == selected_idx {
                        SelectObject(hdc, f_badge as _);
                        let (bw, _) = measure_text(hdc, "Tab", px(60.0), false);
                        cw += bw + px(14.0);
                    }
                    hits.push(HitRect {
                        rc: RECT {
                            left: x,
                            top: pad_outer,
                            right: x + cw,
                            bottom: pad_outer + chip_h,
                        },
                        id: HitId::SuggestChip(i),
                    });
                    x += cw + gap;
                    total_w = x - gap + pad_outer;
                }

                SelectObject(hdc, old_f);
                DeleteObject(f_chip as _);
                DeleteObject(f_badge as _);
                ReleaseDC(hwnd, hdc);

                let total_h = chip_h + pad_outer * 2;
                let word_shift = ((original.chars().count().min(12) as f32) * 7.2 * scale).round() as i32;
                let (wx, wy) = clamp_to_monitor(
                    anchor_x,
                    anchor_y,
                    caret_h,
                    total_w,
                    total_h,
                    word_shift + px(4.0),
                    px(3.0),
                );

                if let Ok(mut g) = st.lock() {
                    g.hits = hits;
                }
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    wx,
                    wy,
                    total_w,
                    total_h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        OverlayMode::Select {
            anchor_x,
            anchor_y,
            caret_h,
            ask_open,
            loading,
            ref result,
            ref note,
            ref error,
            ..
        } => {
            unsafe {
                let card_w = px(400.0);
                let pad = px(10.0);
                let bar_h = px(30.0);
                let close_w = px(28.0);
                let inner_w = card_w - pad * 2;
                let btn_gap = px(5.0);
                let btn_w = (inner_w - close_w - btn_gap * 4) / 4;

                let mut hits = Vec::new();
                let mut bx = pad;
                for (id, _label) in [
                    ("fix", "Fix"),
                    ("natural", "Natural"),
                    ("shorten", "Shorten"),
                    ("custom", "Ask AI"),
                ] {
                    hits.push(HitRect {
                        rc: RECT {
                            left: bx,
                            top: pad,
                            right: bx + btn_w,
                            bottom: pad + bar_h,
                        },
                        id: HitId::Action(id.into()),
                    });
                    bx += btn_w + btn_gap;
                }
                hits.push(HitRect {
                    rc: RECT {
                        left: card_w - pad - close_w,
                        top: pad,
                        right: card_w - pad,
                        bottom: pad + bar_h,
                    },
                    id: HitId::Close,
                });

                let mut y = pad + bar_h;
                if ask_open {
                    y += px(8.0);
                    let edit_h = px(28.0);
                    let go_w = px(44.0);
                    if !edit_hwnd.is_null() {
                        move_window_safe(
                            edit_hwnd,
                            pad + px(8.0),
                            y + px(5.0),
                            inner_w - go_w - px(20.0),
                            edit_h - px(10.0),
                        );
                        ShowWindow(edit_hwnd, SW_SHOW);
                    }
                    hits.push(HitRect {
                        rc: RECT {
                            left: card_w - pad - go_w,
                            top: y,
                            right: card_w - pad,
                            bottom: y + edit_h,
                        },
                        id: HitId::AskGo,
                    });
                    y += edit_h;
                } else if !edit_hwnd.is_null() {
                    ShowWindow(edit_hwnd, SW_HIDE);
                }

                let hdc = GetDC(hwnd);
                let f_body = make_font(px(12.5), FW_NORMAL as i32);
                let old_f = SelectObject(hdc, f_body as _);

                if loading {
                    y += px(8.0) + px(36.0);
                } else if !error.is_empty() {
                    let (_, th) = measure_text(hdc, error, inner_w - px(18.0), true);
                    let box_h = (th + px(16.0)).clamp(px(36.0), px(100.0));
                    y += px(8.0) + box_h;
                    if error.contains("API key") {
                        y += px(8.0);
                        let sw = px(78.0);
                        let sh = px(26.0);
                        hits.push(HitRect {
                            rc: RECT {
                                left: card_w - pad - sw,
                                top: y,
                                right: card_w - pad,
                                bottom: y + sh,
                            },
                            id: HitId::OpenSettings,
                        });
                        y += sh;
                    }
                } else if !result.is_empty() {
                    let (_, th) = measure_text(hdc, result, inner_w - px(18.0), true);
                    let box_h = (th + px(16.0)).clamp(px(38.0), px(150.0));
                    y += px(8.0) + box_h;
                    if !note.is_empty() {
                        y += px(5.0) + px(16.0);
                    }
                    y += px(8.0);
                    let aw = px(68.0);
                    let ah = px(27.0);
                    hits.push(HitRect {
                        rc: RECT {
                            left: card_w - pad - aw,
                            top: y,
                            right: card_w - pad,
                            bottom: y + ah,
                        },
                        id: if st
                            .lock()
                            .ok()
                            .is_some_and(|g| matches!(g.mode, OverlayMode::Select { applied: true, .. }))
                        {
                            HitId::Undo
                        } else {
                            HitId::Apply
                        },
                    });
                    y += ah;
                }

                SelectObject(hdc, old_f);
                DeleteObject(f_body as _);
                ReleaseDC(hwnd, hdc);

                let total_h = y + pad;
                let (wx, wy) = clamp_to_monitor(
                    anchor_x,
                    anchor_y,
                    caret_h,
                    card_w,
                    total_h,
                    px(12.0),
                    px(6.0),
                );

                if let Ok(mut g) = st.lock() {
                    g.hits = hits;
                }

                set_window_activatable(hwnd, ask_open);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    wx,
                    wy,
                    card_w,
                    total_h,
                    if ask_open { SWP_SHOWWINDOW } else { SWP_NOACTIVATE | SWP_SHOWWINDOW },
                );
                if ask_open {
                    SetForegroundWindow(hwnd);
                    PostMessageW(hwnd, WM_FOCUS_EDIT, 0, 0);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
    }
}

#[cfg(windows)]
fn move_window_safe(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::MoveWindow;
    unsafe {
        MoveWindow(hwnd, x, y, w.max(10), h.max(10), 1);
    }
}

#[cfg(windows)]
fn clamp_to_monitor(
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
    width: i32,
    height: i32,
    shift_x: i32,
    gap: i32,
) -> (i32, i32) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    unsafe {
        let mon = MonitorFromPoint(POINT { x: anchor_x, y: anchor_y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let work = if GetMonitorInfoW(mon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
        };
        let mut x = anchor_x - shift_x;
        let mut y = anchor_y - height - gap;
        if y < work.top + 4 {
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
        (x, y)
    }
}

#[cfg(windows)]
fn paint_overlay(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};

    let Some(st) = STATE.get() else { return };
    let (mode, theme, scale, hits, hover_idx) = {
        let Ok(g) = st.lock() else { return };
        (
            g.mode.clone(),
            g.theme.clone(),
            g.scale,
            g.hits.clone(),
            g.hover_idx,
        )
    };
    let pal = resolve_palette(&theme);
    let px = |v: f32| (v * scale).round() as i32;

    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut crc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut crc);
        let w = crc.right - crc.left;
        let h = crc.bottom - crc.top;
        if w <= 0 || h <= 0 {
            EndPaint(hwnd, &ps);
            return;
        }

        let mem_dc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, bmp);

        // Background
        let bg_br = CreateSolidBrush(pal.bg);
        FillRect(mem_dc, &crc, bg_br);
        DeleteObject(bg_br);

        let f_med = make_font(px(12.5), FW_MEDIUM as i32);
        let f_semi = make_font(px(12.0), FW_SEMIBOLD as i32);
        let f_norm = make_font(px(12.5), FW_NORMAL as i32);
        let f_badge = make_font(px(10.0), FW_SEMIBOLD as i32);
        let f_note = make_font(px(11.0), FW_NORMAL as i32);
        let old_f = SelectObject(mem_dc, f_med as _);

        match mode {
            OverlayMode::Hidden => {}
            OverlayMode::Suggest {
                ref candidates,
                selected_idx,
                ..
            } => {
                for (hi, hr) in hits.iter().enumerate() {
                    if let HitId::SuggestChip(ci) = hr.id {
                        let Some(word) = candidates.get(ci) else { continue };
                        let is_sel = ci == selected_idx;
                        let is_hov = hover_idx == Some(hi);
                        let fill = if is_sel {
                            pal.well
                        } else if is_hov {
                            pal.hover
                        } else {
                            pal.bg
                        };
                        let stroke = if is_sel { pal.accent } else if is_hov { pal.border } else { pal.bg };
                        draw_round_box(mem_dc, &hr.rc, px(8.0), fill, stroke);

                        SelectObject(mem_dc, if is_sel { f_semi } else { f_med } as _);
                        let color = if is_sel { pal.accent } else { pal.text };
                        if is_sel {
                            let (bw, _) = measure_text(mem_dc, "Tab", px(40.0), false);
                            let badge_w = bw + px(10.0);
                            let badge_h = px(16.0);
                            let text_rc = RECT {
                                left: hr.rc.left + px(9.0),
                                top: hr.rc.top,
                                right: hr.rc.right - badge_w - px(8.0),
                                bottom: hr.rc.bottom,
                            };
                            draw_text(mem_dc, word, &text_rc, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                            let brc = RECT {
                                left: hr.rc.right - badge_w - px(5.0),
                                top: hr.rc.top + (hr.rc.bottom - hr.rc.top - badge_h) / 2,
                                right: hr.rc.right - px(5.0),
                                bottom: hr.rc.top + (hr.rc.bottom - hr.rc.top + badge_h) / 2,
                            };
                            draw_round_box(mem_dc, &brc, px(5.0), pal.badge_bg, pal.border);
                            SelectObject(mem_dc, f_badge as _);
                            draw_text(mem_dc, "Tab", &brc, pal.muted, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        } else {
                            draw_text(mem_dc, word, &hr.rc, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        }
                    }
                }
            }
            OverlayMode::Select {
                ref active_mode,
                ask_open,
                loading,
                ref result,
                ref note,
                ref error,
                applied,
                ..
            } => {
                let pad = px(10.0);
                let mut bar_bottom = pad + px(30.0);

                for (hi, hr) in hits.iter().enumerate() {
                    let is_hov = hover_idx == Some(hi);
                    match &hr.id {
                        HitId::Action(id) => {
                            let label = match id.as_str() {
                                "fix" => "Fix",
                                "natural" => "Natural",
                                "shorten" => "Shorten",
                                "custom" => "Ask AI",
                                _ => id.as_str(),
                            };
                            let is_active = active_mode.as_deref() == Some(id.as_str())
                                || (id == "custom" && ask_open);
                            let fill = if is_active {
                                pal.accent
                            } else if is_hov {
                                pal.hover
                            } else {
                                pal.well
                            };
                            let stroke = if is_active { pal.accent } else { pal.border };
                            draw_round_box(mem_dc, &hr.rc, px(8.0), fill, stroke);
                            SelectObject(mem_dc, f_semi as _);
                            draw_text(
                                mem_dc,
                                label,
                                &hr.rc,
                                if is_active { pal.on_accent } else { pal.text },
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        HitId::Close => {
                            if is_hov {
                                draw_round_box(mem_dc, &hr.rc, px(7.0), pal.hover, pal.hover);
                            }
                            SelectObject(mem_dc, f_med as _);
                            draw_text(
                                mem_dc,
                                "×",
                                &hr.rc,
                                if is_hov { pal.text } else { pal.muted },
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        HitId::AskGo => {
                            let input_rc = RECT {
                                left: pad,
                                top: hr.rc.top,
                                right: hr.rc.left - px(6.0),
                                bottom: hr.rc.bottom,
                            };
                            draw_round_box(mem_dc, &input_rc, px(8.0), pal.well, pal.accent);
                            draw_round_box(
                                mem_dc,
                                &hr.rc,
                                px(8.0),
                                if is_hov { pal.accent_hover } else { pal.accent },
                                pal.accent,
                            );
                            SelectObject(mem_dc, f_semi as _);
                            draw_text(mem_dc, "Go", &hr.rc, pal.on_accent, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                            bar_bottom = hr.rc.bottom;
                        }
                        HitId::Apply => {
                            draw_round_box(
                                mem_dc,
                                &hr.rc,
                                px(8.0),
                                if is_hov { pal.accent_hover } else { pal.accent },
                                pal.accent,
                            );
                            SelectObject(mem_dc, f_semi as _);
                            draw_text(mem_dc, "Apply", &hr.rc, pal.on_accent, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        }
                        HitId::Undo => {
                            draw_round_box(
                                mem_dc,
                                &hr.rc,
                                px(8.0),
                                if is_hov { pal.hover } else { pal.well },
                                pal.border,
                            );
                            SelectObject(mem_dc, f_semi as _);
                            draw_text(mem_dc, "Undo", &hr.rc, pal.text, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        }
                        HitId::OpenSettings => {
                            draw_round_box(
                                mem_dc,
                                &hr.rc,
                                px(8.0),
                                if is_hov { pal.hover } else { pal.well },
                                pal.border,
                            );
                            SelectObject(mem_dc, f_semi as _);
                            draw_text(mem_dc, "Settings", &hr.rc, pal.text, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                        }
                        HitId::SuggestChip(_) => {}
                    }
                }

                let inner_w = w - pad * 2;
                let mut y = bar_bottom + px(8.0);
                SelectObject(mem_dc, f_norm as _);

                if loading {
                    let brc = RECT { left: pad, top: y, right: w - pad, bottom: y + px(36.0) };
                    draw_round_box(mem_dc, &brc, px(8.0), pal.well, pal.border);
                    let trc = RECT { left: brc.left + px(10.0), top: brc.top, right: brc.right - px(10.0), bottom: brc.bottom };
                    draw_text(mem_dc, "Thinking…", &trc, pal.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                } else if !error.is_empty() {
                    let (_, th) = measure_text(mem_dc, error, inner_w - px(18.0), true);
                    let box_h = (th + px(16.0)).clamp(px(36.0), px(100.0));
                    let brc = RECT { left: pad, top: y, right: w - pad, bottom: y + box_h };
                    draw_round_box(mem_dc, &brc, px(8.0), pal.well, pal.border);
                    let trc = RECT { left: brc.left + px(9.0), top: brc.top + px(8.0), right: brc.right - px(9.0), bottom: brc.bottom - px(6.0) };
                    draw_text(mem_dc, error, &trc, pal.danger, DT_LEFT | DT_WORDBREAK);
                } else if !result.is_empty() {
                    let (_, th) = measure_text(mem_dc, result, inner_w - px(18.0), true);
                    let box_h = (th + px(16.0)).clamp(px(38.0), px(150.0));
                    let brc = RECT { left: pad, top: y, right: w - pad, bottom: y + box_h };
                    draw_round_box(mem_dc, &brc, px(8.0), pal.well, pal.border);
                    let trc = RECT { left: brc.left + px(9.0), top: brc.top + px(8.0), right: brc.right - px(9.0), bottom: brc.bottom - px(6.0) };
                    draw_text(mem_dc, result, &trc, pal.text, DT_LEFT | DT_WORDBREAK);
                    y += box_h;
                    if !note.is_empty() {
                        y += px(5.0);
                        SelectObject(mem_dc, f_note as _);
                        let nrc = RECT { left: pad + px(3.0), top: y, right: w - pad - px(3.0), bottom: y + px(16.0) };
                        draw_text(mem_dc, note, &nrc, pal.muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    }
                    let _ = applied;
                }
            }
        }

        SelectObject(mem_dc, old_f);
        DeleteObject(f_med as _);
        DeleteObject(f_semi as _);
        DeleteObject(f_norm as _);
        DeleteObject(f_badge as _);
        DeleteObject(f_note as _);

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }
}

#[cfg(windows)]
fn handle_click(hwnd: HWND, hit: HitId) {
    let Some(st) = STATE.get() else { return };
    let mut action_to_emit: Option<OverlayAction> = None;
    let mut need_sync = false;

    if let Ok(mut g) = st.lock() {
        match hit {
            HitId::SuggestChip(idx) => {
                if let OverlayMode::Suggest {
                    ref original,
                    ref candidates,
                    ..
                } = g.mode
                {
                    if let Some(repl) = candidates.get(idx).cloned() {
                        action_to_emit = Some(OverlayAction::AcceptSuggest {
                            original: original.clone(),
                            replacement: repl,
                        });
                        g.mode = OverlayMode::Hidden;
                        need_sync = true;
                    }
                }
            }
            HitId::Action(mode_id) => {
                if let OverlayMode::Select {
                    ref text,
                    ref mut active_mode,
                    ref mut ask_open,
                    ref mut loading,
                    ref mut result,
                    ref mut note,
                    ref mut error,
                    ref mut applied,
                    ..
                } = g.mode
                {
                    if mode_id == "custom" {
                        *active_mode = Some("custom".into());
                        *ask_open = true;
                        error.clear();
                        *applied = false;
                        need_sync = true;
                    } else {
                        *active_mode = Some(mode_id.clone());
                        *ask_open = false;
                        *loading = true;
                        result.clear();
                        note.clear();
                        error.clear();
                        *applied = false;
                        need_sync = true;
                        action_to_emit = Some(OverlayAction::RunAi {
                            mode: mode_id,
                            text: text.clone(),
                            custom_prompt: None,
                        });
                    }
                }
            }
            HitId::AskGo => {
                let prompt = get_edit_text(g.edit_hwnd as HWND).trim().to_string();
                if !prompt.is_empty() {
                    if let OverlayMode::Select {
                        ref text,
                        ref mut loading,
                        ref mut result,
                        ref mut note,
                        ref mut error,
                        ref mut applied,
                        ..
                    } = g.mode
                    {
                        *loading = true;
                        result.clear();
                        note.clear();
                        error.clear();
                        *applied = false;
                        need_sync = true;
                        action_to_emit = Some(OverlayAction::RunAi {
                            mode: "custom".into(),
                            text: text.clone(),
                            custom_prompt: Some(prompt),
                        });
                    }
                }
            }
            HitId::Apply => {
                if let OverlayMode::Select {
                    hwnd: target,
                    ref result,
                    ref mut applied,
                    ..
                } = g.mode
                {
                    if !result.is_empty() {
                        *applied = true;
                        need_sync = true;
                        action_to_emit = Some(OverlayAction::ApplyText {
                            hwnd: target,
                            text: result.clone(),
                        });
                    }
                }
            }
            HitId::Undo => {
                if let OverlayMode::Select { hwnd: target, .. } = g.mode {
                    g.mode = OverlayMode::Hidden;
                    need_sync = true;
                    action_to_emit = Some(OverlayAction::Undo { hwnd: target });
                }
            }
            HitId::OpenSettings => {
                g.mode = OverlayMode::Hidden;
                need_sync = true;
                action_to_emit = Some(OverlayAction::OpenSettings);
            }
            HitId::Close => {
                g.mode = OverlayMode::Hidden;
                need_sync = true;
                action_to_emit = Some(OverlayAction::Dismiss);
            }
        }
    }

    if need_sync {
        sync_and_layout(hwnd);
    }
    if let Some(act) = action_to_emit {
        if let Ok(g) = st.lock() {
            (g.on_action)(act);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const WM_MOUSELEAVE: u32 = 0x02A3;
    match msg {
        WM_CREATE => {
            let _ = lparam as *const CREATESTRUCTW;
            0
        }
        WM_SYNC_STATE => {
            sync_and_layout(hwnd);
            0
        }
        WM_FOCUS_EDIT => {
            if let Some(st) = STATE.get() {
                if let Ok(g) = st.lock() {
                    if g.edit_hwnd != 0 {
                        SetFocus(g.edit_hwnd as HWND);
                    }
                }
            }
            0
        }
        WM_EDIT_SUBMIT => {
            handle_click(hwnd, HitId::AskGo);
            0
        }
        WM_EDIT_ESCAPE => {
            handle_click(hwnd, HitId::Close);
            0
        }
        WM_CTLCOLOREDIT => {
            if let Some(st) = STATE.get() {
                if let Ok(g) = st.lock() {
                    let pal = resolve_palette(&g.theme);
                    let hdc = wparam as HDC;
                    SetTextColor(hdc, pal.text);
                    windows_sys::Win32::Graphics::Gdi::SetBkColor(hdc, pal.well);
                    return g.edit_bg_brush as LRESULT;
                }
            }
            0
        }
        WM_PAINT => {
            paint_overlay(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let Some(st) = STATE.get() {
                let changed = if let Ok(mut g) = st.lock() {
                    if !g.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        g.tracking_leave = true;
                    }
                    let next = g.hits.iter().position(|h| {
                        x >= h.rc.left && x <= h.rc.right && y >= h.rc.top && y <= h.rc.bottom
                    });
                    if next != g.hover_idx {
                        g.hover_idx = next;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if changed {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = STATE.get() {
                if let Ok(mut g) = st.lock() {
                    g.tracking_leave = false;
                    if g.hover_idx.take().is_some() {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = STATE.get().and_then(|st| {
                st.lock().ok().and_then(|g| {
                    g.hits
                        .iter()
                        .find(|h| x >= h.rc.left && x <= h.rc.right && y >= h.rc.top && y <= h.rc.bottom)
                        .map(|h| h.id.clone())
                })
            });
            if let Some(id) = hit {
                handle_click(hwnd, id);
            }
            0
        }
        WM_COMMAND => {
            let _ = wparam;
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(not(windows))]
pub fn start_overlay<F>(_initial_theme: String, _on_action: F)
where
    F: Fn(OverlayAction) + Send + Sync + 'static,
{
}
#[cfg(not(windows))]
pub fn overlay_hwnd() -> isize { 0 }
#[cfg(not(windows))]
pub fn set_theme(_theme: &str) {}
#[cfg(not(windows))]
pub fn show_suggest(_o: String, _c: Vec<String>, _x: i32, _y: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn set_suggest_index(_idx: usize) {}
#[cfg(not(windows))]
pub fn show_select(_t: String, _hwnd: isize, _x: i32, _y: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn set_ai_result(_r: Result<(String, Option<String>), String>) {}
#[cfg(not(windows))]
pub fn hide() {}
