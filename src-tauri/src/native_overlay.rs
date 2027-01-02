#[cfg(windows)]
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, SetBkColor, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    CLEARTYPE_QUALITY, DEFAULT_CHARSET, DIB_RGB_COLORS, FW_NORMAL, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, MoveWindow, PostMessageW,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW,
    ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_APP,
    WM_CHAR, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_USER,
    WNDCLASSEXW, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

#[derive(Debug, Clone)]
pub enum OverlayAction {
    AcceptSuggest { original: String, replacement: String },
    AddWord { word: String },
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
        is_typo: bool,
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
struct GlassTheme {
    dark: bool,
    edit_bg: u32, // Win32 COLORREF (0x00BBGGRR)
    edit_fg: u32, // Win32 COLORREF (0x00BBGGRR)
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const fn argb(a: u8, rrggbb: u32) -> u32 {
    ((a as u32) << 24) | (rrggbb & 0x00FF_FFFF)
}

const GLASS_DARK: GlassTheme = GlassTheme {
    dark: true,
    edit_bg: rgb(0x22, 0x22, 0x22),
    edit_fg: rgb(0xF5, 0xF5, 0xF5),
};

const GLASS_LIGHT: GlassTheme = GlassTheme {
    dark: false,
    edit_bg: rgb(0xF2, 0xF2, 0xF2),
    edit_fg: rgb(0x14, 0x14, 0x14),
};

#[derive(Debug, Clone)]
enum HitId {
    SuggestChip(usize),
    AddWord,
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

#[cfg(windows)]
mod gdiplus {
    use super::argb;
    use core::ffi::c_void;

    pub const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
    pub const SMOOTHING_MODE_ANTI_ALIAS: i32 = 4;
    pub const PIXEL_OFFSET_MODE_HALF: i32 = 4;
    pub const TEXT_HINT_ANTI_ALIAS_GRID_FIT: i32 = 3;
    pub const UNIT_PIXEL: i32 = 2;
    pub const ALIGN_NEAR: i32 = 0;
    pub const ALIGN_CENTER: i32 = 1;
    pub const FMT_FLAG_NO_WRAP: i32 = 0x1000;
    pub const TRIM_ELLIPSIS_CHAR: i32 = 3;

    #[repr(C)]
    pub struct StartupInput {
        pub gdiplus_version: u32,
        pub debug_event_callback: *const c_void,
        pub suppress_background_thread: i32,
        pub suppress_external_codecs: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RectF {
        pub x: f32,
        pub y: f32,
        pub width: f32,
        pub height: f32,
    }

    #[link(name = "gdiplus")]
    extern "system" {
        pub fn GdiplusStartup(
            token: *mut usize,
            input: *const StartupInput,
            output: *mut c_void,
        ) -> i32;
        pub fn GdipCreateBitmapFromScan0(
            width: i32,
            height: i32,
            stride: i32,
            format: i32,
            scan0: *mut u8,
            bitmap: *mut *mut c_void,
        ) -> i32;
        pub fn GdipDisposeImage(image: *mut c_void) -> i32;
        pub fn GdipGetImageGraphicsContext(image: *mut c_void, graphics: *mut *mut c_void) -> i32;
        pub fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
        pub fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
        pub fn GdipSetPixelOffsetMode(graphics: *mut c_void, mode: i32) -> i32;
        pub fn GdipSetTextRenderingHint(graphics: *mut c_void, hint: i32) -> i32;
        pub fn GdipGraphicsClear(graphics: *mut c_void, color: u32) -> i32;
        pub fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
        pub fn GdipAddPathArc(
            path: *mut c_void,
            x: f32,
            y: f32,
            width: f32,
            height: f32,
            start_angle: f32,
            sweep_angle: f32,
        ) -> i32;
        pub fn GdipClosePathFigure(path: *mut c_void) -> i32;
        pub fn GdipDeletePath(path: *mut c_void) -> i32;
        pub fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
        pub fn GdipDeleteBrush(brush: *mut c_void) -> i32;
        pub fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
        pub fn GdipDeletePen(pen: *mut c_void) -> i32;
        pub fn GdipFillPath(graphics: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
        pub fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
        pub fn GdipDrawLine(
            graphics: *mut c_void,
            pen: *mut c_void,
            x1: f32,
            y1: f32,
            x2: f32,
            y2: f32,
        ) -> i32;
        pub fn GdipCreateFontFamilyFromName(
            name: *const u16,
            collection: *mut c_void,
            family: *mut *mut c_void,
        ) -> i32;
        pub fn GdipDeleteFontFamily(family: *mut c_void) -> i32;
        pub fn GdipCreateFont(
            family: *const c_void,
            em_size: f32,
            style: i32,
            unit: i32,
            font: *mut *mut c_void,
        ) -> i32;
        pub fn GdipDeleteFont(font: *mut c_void) -> i32;
        pub fn GdipStringFormatGetGenericTypographic(format: *mut *mut c_void) -> i32;
        pub fn GdipCloneStringFormat(format: *const c_void, new_format: *mut *mut c_void) -> i32;
        pub fn GdipDeleteStringFormat(format: *mut c_void) -> i32;
        pub fn GdipSetStringFormatAlign(format: *mut c_void, align: i32) -> i32;
        pub fn GdipSetStringFormatLineAlign(format: *mut c_void, align: i32) -> i32;
        pub fn GdipSetStringFormatFlags(format: *mut c_void, flags: i32) -> i32;
        pub fn GdipSetStringFormatTrimming(format: *mut c_void, trimming: i32) -> i32;
        pub fn GdipMeasureString(
            graphics: *mut c_void,
            string: *const u16,
            length: i32,
            font: *const c_void,
            layout_rect: *const RectF,
            string_format: *const c_void,
            bounding_box: *mut RectF,
            codepoints_fitted: *mut i32,
            lines_filled: *mut i32,
        ) -> i32;
        pub fn GdipDrawString(
            graphics: *mut c_void,
            string: *const u16,
            length: i32,
            font: *const c_void,
            layout_rect: *const RectF,
            string_format: *const c_void,
            brush: *const c_void,
        ) -> i32;
    }

    pub unsafe fn make_round_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> *mut c_void {
        let d = (radius * 2.0).min(w).min(h).max(1.0);
        let mut path = std::ptr::null_mut();
        GdipCreatePath(0, &mut path);
        if !path.is_null() {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        path
    }

    pub unsafe fn fill_round(g: *mut c_void, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        let path = make_round_path(x, y, w, h, r);
        let mut br = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut br);
        if !path.is_null() && !br.is_null() {
            GdipFillPath(g, br, path);
        }
        if !br.is_null() { GdipDeleteBrush(br); }
        if !path.is_null() { GdipDeletePath(path); }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn stroke_round(
        g: *mut c_void,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: u32,
        width: f32,
    ) {
        let path = make_round_path(x, y, w, h, r);
        let mut pen = std::ptr::null_mut();
        GdipCreatePen1(color, width, UNIT_PIXEL, &mut pen);
        if !path.is_null() && !pen.is_null() {
            GdipDrawPath(g, pen, path);
        }
        if !pen.is_null() { GdipDeletePen(pen); }
        if !path.is_null() { GdipDeletePath(path); }
    }

    pub unsafe fn draw_hline(g: *mut c_void, x1: f32, x2: f32, y: f32, color: u32) {
        let mut pen = std::ptr::null_mut();
        GdipCreatePen1(color, 1.0, UNIT_PIXEL, &mut pen);
        if !pen.is_null() {
            GdipDrawLine(g, pen, x1, y, x2, y);
            GdipDeletePen(pen);
        }
    }

    /// Uniform translucent Apple Liquid Glass (zero body gradient wash).
    /// Relies on uniform smoked/frosted opacity + crisp double optical lensing ring.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn paint_surface(
        g: *mut c_void,
        ox: f32,
        oy: f32,
        w: f32,
        h: f32,
        r: f32,
        dark: bool,
        is_card: bool,
    ) {
        let shadow_layers: &[(f32, f32, u8)] = match (dark, is_card) {
            (true, true) => &[(10.0, 5.5, 10), (5.5, 3.0, 18), (2.0, 1.2, 28)],
            (true, false) => &[(7.0, 3.5, 10), (3.5, 2.0, 16), (1.2, 0.8, 24)],
            (false, true) => &[(10.0, 5.5, 5), (5.5, 3.0, 8), (2.0, 1.2, 12)],
            (false, false) => &[(7.0, 3.5, 5), (3.5, 2.0, 8), (1.2, 0.8, 12)],
        };
        for &(spread, dy, a) in shadow_layers {
            fill_round(
                g,
                ox - spread,
                oy - spread * 0.4 + dy,
                w + spread * 2.0,
                h + spread * 0.85,
                r + spread * 0.65,
                argb(a, 0x000000),
            );
        }

        if dark {
            let body_a = if is_card { 214 } else { 200 };
            fill_round(g, ox, oy, w, h, r, argb(body_a, 0x161618));
            // Subtle inner optical lensing ring (1px inset) + crisp outer glass rim.
            stroke_round(
                g,
                ox + 1.5,
                oy + 1.5,
                w - 3.0,
                h - 3.0,
                (r - 1.5).max(1.0),
                argb(18, 0xFFFFFF),
                1.0,
            );
            stroke_round(
                g,
                ox + 0.5,
                oy + 0.5,
                w - 1.0,
                h - 1.0,
                (r - 0.5).max(1.0),
                argb(54, 0xFFFFFF),
                1.0,
            );
        } else {
            let body_a = if is_card { 222 } else { 206 };
            fill_round(g, ox, oy, w, h, r, argb(body_a, 0xFAFAFC));
            // Pure white inner optical ring + crisp neutral glass edge.
            stroke_round(
                g,
                ox + 1.5,
                oy + 1.5,
                w - 3.0,
                h - 3.0,
                (r - 1.5).max(1.0),
                argb(210, 0xFFFFFF),
                1.0,
            );
            stroke_round(
                g,
                ox + 0.5,
                oy + 0.5,
                w - 1.0,
                h - 1.0,
                (r - 0.5).max(1.0),
                argb(30, 0x000000),
                1.0,
            );
        }
    }

    pub unsafe fn measure_str(
        g: *mut c_void,
        text: &str,
        font: *const c_void,
        fmt: *const c_void,
        max_w: f32,
    ) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, 0.0);
        }
        let u16s: Vec<u16> = text.encode_utf16().collect();
        let layout = RectF { x: 0.0, y: 0.0, width: max_w.max(10.0), height: 1000.0 };
        let mut out = RectF { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };
        GdipMeasureString(
            g,
            u16s.as_ptr(),
            u16s.len() as i32,
            font,
            &layout,
            fmt,
            &mut out,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        (out.width, out.height)
    }

    pub unsafe fn draw_str(
        g: *mut c_void,
        text: &str,
        font: *const c_void,
        fmt: *const c_void,
        rect: RectF,
        color: u32,
    ) {
        if text.is_empty() {
            return;
        }
        let u16s: Vec<u16> = text.encode_utf16().collect();
        let mut br = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut br);
        if !br.is_null() {
            GdipDrawString(g, u16s.as_ptr(), u16s.len() as i32, font, &rect, fmt, br);
            GdipDeleteBrush(br);
        }
    }
}

struct OverlayInner {
    hwnd: isize,
    pill_hwnd: isize,
    card_hwnd: isize,
    ask_host_hwnd: isize,
    edit_hwnd: isize,
    theme: String,
    mode: OverlayMode,
    hits: Vec<HitRect>,
    hover_idx: Option<usize>,
    tracking_pill: bool,
    tracking_card: bool,
    scale: f32,
    on_action: Arc<dyn Fn(OverlayAction) + Send + Sync>,
    edit_bg_brush: isize,
}

#[cfg(windows)]
const WM_SYNC_STATE: u32 = WM_APP + 17;
#[cfg(windows)]
const WM_FOCUS_EDIT: u32 = WM_APP + 18;
#[cfg(windows)]
const WM_FORCE_HIDE: u32 = WM_APP + 21;
#[cfg(windows)]
const WM_EDIT_SUBMIT: u32 = WM_USER + 42;
#[cfg(windows)]
const WM_EDIT_ESCAPE: u32 = WM_USER + 43;
#[cfg(windows)]
const ID_ASK_EDIT: isize = 2001;
#[cfg(windows)]
const TIMER_FG_WATCH: usize = 1;

#[cfg(windows)]
static STATE: OnceLock<Arc<Mutex<OverlayInner>>> = OnceLock::new();
#[cfg(windows)]
static ORIG_EDIT_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static ROUTER_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static IS_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static SUGGEST_FG_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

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
fn resolve_glass(theme: &str) -> GlassTheme {
    match theme {
        "dark" => GLASS_DARK,
        "light" => GLASS_LIGHT,
        _ => {
            if is_system_dark() {
                GLASS_DARK
            } else {
                GLASS_LIGHT
            }
        }
    }
}

#[cfg(windows)]
fn make_edit_font(px: i32) -> isize {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            FW_NORMAL as i32,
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
fn has_emoji_glyph(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        u >= 0x1F000
            || (0x2600..=0x27BF).contains(&u)
            || (0x2300..=0x23FF).contains(&u)
            || (0x2B00..=0x2BFF).contains(&u)
            || u == 0x200D
            || u == 0xFE0F
    })
}

#[cfg(windows)]
fn format_add_label(word: &str) -> String {
    if word.chars().count() > 12 {
        let short: String = word.chars().take(11).collect();
        format!("+{short}…")
    } else {
        format!("+{word}")
    }
}

#[cfg(windows)]
pub fn start_overlay<F>(initial_theme: String, on_action: F)
where
    F: Fn(OverlayAction) + Send + Sync + 'static,
{
    let inner = Arc::new(Mutex::new(OverlayInner {
        hwnd: 0,
        pill_hwnd: 0,
        card_hwnd: 0,
        ask_host_hwnd: 0,
        edit_hwnd: 0,
        theme: initial_theme,
        mode: OverlayMode::Hidden,
        hits: Vec::new(),
        hover_idx: None,
        tracking_pill: false,
        tracking_card: false,
        scale: 1.0,
        on_action: Arc::new(on_action),
        edit_bg_brush: 0,
    }));
    let _ = STATE.set(inner);
    std::thread::spawn(run_overlay_thread);
}

#[cfg(windows)]
pub fn overlay_hwnd() -> isize {
    STATE.get().and_then(|s| s.lock().ok()).map(|g| g.hwnd).unwrap_or(0)
}
#[cfg(windows)]
pub fn pill_hwnd() -> isize {
    STATE.get().and_then(|s| s.lock().ok()).map(|g| g.pill_hwnd).unwrap_or(0)
}
#[cfg(windows)]
pub fn card_hwnd() -> isize {
    STATE.get().and_then(|s| s.lock().ok()).map(|g| g.card_hwnd).unwrap_or(0)
}
#[cfg(windows)]
pub fn ask_hwnd() -> isize {
    STATE.get().and_then(|s| s.lock().ok()).map(|g| g.ask_host_hwnd).unwrap_or(0)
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
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0); }
        }
    }
}

#[cfg(windows)]
pub fn show_suggest(
    original: String,
    candidates: Vec<String>,
    is_typo: bool,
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
                is_typo,
                anchor_x,
                anchor_y,
                caret_h,
            };
            g.hover_idx = None;
            g.hwnd
        };
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0); }
        }
    }
}

#[cfg(windows)]
pub fn set_suggest_index(idx: usize) {
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            if let OverlayMode::Suggest { ref mut selected_idx, .. } = g.mode {
                *selected_idx = idx;
                g.hwnd
            } else {
                0
            }
        };
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0); }
        }
    }
}

#[cfg(windows)]
pub fn show_select(text: String, hwnd_target: isize, anchor_x: i32, anchor_y: i32, caret_h: i32) {
    let compose_mode = text.trim().is_empty();
    if let Some(st) = STATE.get() {
        let hwnd = {
            let Ok(mut g) = st.lock() else { return };
            g.mode = OverlayMode::Select {
                text,
                hwnd: hwnd_target,
                anchor_x,
                anchor_y,
                caret_h,
                active_mode: if compose_mode { Some("custom".into()) } else { None },
                ask_open: compose_mode,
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
            let wparam = if compose_mode { 1usize } else { 0usize };
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, wparam, 0); }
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
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0); }
        }
    }
}

#[cfg(windows)]
pub fn is_visible() -> bool {
    IS_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Lock-free hide safe to invoke directly from WH_KEYBOARD_LL / WH_MOUSE_LL hooks.
#[cfg(windows)]
pub fn hide_fast() {
    let hwnd = ROUTER_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd as HWND, WM_FORCE_HIDE, 0, 0); }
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
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_STATE, 0, 0); }
        }
    }
}

#[cfg(windows)]
fn run_overlay_thread() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW;

    unsafe {
        let mut gdip_token: usize = 0;
        let gdip_in = gdiplus::StartupInput {
            gdiplus_version: 1,
            debug_event_callback: std::ptr::null(),
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        let _ = gdiplus::GdiplusStartup(&mut gdip_token, &gdip_in, std::ptr::null_mut());

        let hinst = GetModuleHandleW(std::ptr::null());
        let cursor = LoadCursorW(std::ptr::null_mut(), 32512 as *const u16); // IDC_ARROW

        let reg_cls = |name: &str, proc: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC| {
            let wname = wide(name);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: proc,
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: cursor,
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: wname.as_ptr(),
                hIconSm: std::ptr::null_mut(),
            };
            RegisterClassExW(&wc);
            wname
        };

        let host_cls = reg_cls("NeatOverlayHost", Some(host_wnd_proc));
        let pill_cls = reg_cls("NeatPillOverlay", Some(pill_wnd_proc));
        let card_cls = reg_cls("NeatCardOverlay", Some(card_wnd_proc));
        let ask_cls = reg_cls("NeatAskHost", Some(ask_host_wnd_proc));

        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            host_cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            0, 0, 1, 1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let pill_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            pill_cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            0, 0, 100, 40,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        let card_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            card_cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            0, 0, 420, 80,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        // Seamless borderless input host sitting inside the glass Ask AI well when open.
        // Owned by hidden host hwnd (not the layered card) so activation never fights WS_EX_NOACTIVATE.
        let ask_host_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            ask_cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            0, 0, 260, 24,
            hwnd,
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        let edit_hwnd = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0, 0, 260, 22,
            ask_host_hwnd,
            ID_ASK_EDIT as _,
            hinst,
            std::ptr::null(),
        );
        if !edit_hwnd.is_null() {
            let p = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC);
            ORIG_EDIT_PROC.store(p, std::sync::atomic::Ordering::Relaxed);
            SetWindowLongPtrW(edit_hwnd, GWLP_USERDATA, hwnd as isize);
            SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, ask_edit_subclass_proc as *const () as isize);
        }

        let dpi = {
            use windows::Win32::Foundation::HWND as WinHWND;
            use windows::Win32::UI::HiDpi::GetDpiForWindow;
            GetDpiForWindow(WinHWND(hwnd))
        };
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

        ROUTER_HWND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
        if let Some(st) = STATE.get() {
            if let Ok(mut g) = st.lock() {
                g.hwnd = hwnd as isize;
                g.pill_hwnd = pill_hwnd as isize;
                g.card_hwnd = card_hwnd as isize;
                g.ask_host_hwnd = ask_host_hwnd as isize;
                g.edit_hwnd = edit_hwnd as isize;
                g.scale = scale;
                let glass = resolve_glass(&g.theme);
                g.edit_bg_brush = CreateSolidBrush(glass.edit_bg) as isize;
            }
        }

        if !edit_hwnd.is_null() {
            let f = make_edit_font((14.5 * scale).round() as i32);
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
    let router = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
    if msg == WM_KEYDOWN {
        let vk = wparam as u16;
        if vk == VK_RETURN {
            PostMessageW(router, WM_EDIT_SUBMIT, 0, 0);
            return 0;
        }
        if vk == VK_ESCAPE {
            PostMessageW(router, WM_EDIT_ESCAPE, 0, 0);
            return 0;
        }
    }
    if msg == WM_CHAR && (wparam as u16 == VK_RETURN || wparam as u16 == VK_ESCAPE) {
        return 0;
    }
    let orig = ORIG_EDIT_PROC.load(std::sync::atomic::Ordering::Relaxed);
    if orig != 0 {
        let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            std::mem::transmute(orig);
        CallWindowProcW(Some(f), hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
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
fn clamp_to_monitor(
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
    width: i32,
    height: i32,
    shift_x: i32,
    gap: i32,
) -> (i32, i32) {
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
unsafe fn new_dib_canvas(
    mem_dc: HDC,
    w: i32,
    h: i32,
) -> (*mut core::ffi::c_void, *mut core::ffi::c_void, *mut core::ffi::c_void) {
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [std::mem::zeroed()],
    };
    let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    let mut gdip_bmp = std::ptr::null_mut();
    let mut g = std::ptr::null_mut();
    gdiplus::GdipCreateBitmapFromScan0(
        w, h, w * 4, gdiplus::PIXEL_FORMAT_32BPP_PARGB, bits as *mut u8, &mut gdip_bmp,
    );
    gdiplus::GdipGetImageGraphicsContext(gdip_bmp, &mut g);
    gdiplus::GdipSetSmoothingMode(g, gdiplus::SMOOTHING_MODE_ANTI_ALIAS);
    gdiplus::GdipSetPixelOffsetMode(g, gdiplus::PIXEL_OFFSET_MODE_HALF);
    gdiplus::GdipSetTextRenderingHint(g, gdiplus::TEXT_HINT_ANTI_ALIAS_GRID_FIT);
    (dib, gdip_bmp, g)
}

#[cfg(windows)]
unsafe fn make_fmt(align: i32, line_align: i32, flags: i32, ellipsis: bool) -> *mut core::ffi::c_void {
    let mut base = std::ptr::null_mut();
    gdiplus::GdipStringFormatGetGenericTypographic(&mut base);
    let mut fmt = std::ptr::null_mut();
    gdiplus::GdipCloneStringFormat(base, &mut fmt);
    if !fmt.is_null() {
        gdiplus::GdipSetStringFormatAlign(fmt, align);
        gdiplus::GdipSetStringFormatLineAlign(fmt, line_align);
        gdiplus::GdipSetStringFormatFlags(fmt, flags);
        if ellipsis {
            gdiplus::GdipSetStringFormatTrimming(fmt, gdiplus::TRIM_ELLIPSIS_CHAR);
        }
    }
    fmt
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn render_pill_layered(
    pill_hwnd: HWND,
    original: &str,
    candidates: &[String],
    selected_idx: usize,
    is_typo: bool,
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
    glass: GlassTheme,
    scale: f32,
    hover_idx: Option<usize>,
) -> Vec<HitRect> {
    if pill_hwnd.is_null() {
        return Vec::new();
    }
    let px = |v: f32| v * scale;
    let shadow_pad = px(10.0).ceil() as i32;
    let pad_x = px(5.0);
    let pad_y = px(4.0);
    let gap = px(2.0);
    let chip_h = px(30.0);
    let pill_h = chip_h + pad_y * 2.0;

    unsafe {
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let (s_dib, s_bmp, s_g) = new_dib_canvas(mem_dc, 1, 1);

        let family_name = wide("Segoe UI");
        let mut family = std::ptr::null_mut();
        gdiplus::GdipCreateFontFamilyFromName(family_name.as_ptr(), std::ptr::null_mut(), &mut family);
        let emoji_family_name = wide("Segoe UI Emoji");
        let mut emoji_family = std::ptr::null_mut();
        gdiplus::GdipCreateFontFamilyFromName(
            emoji_family_name.as_ptr(),
            std::ptr::null_mut(),
            &mut emoji_family,
        );
        let mut f_chip = std::ptr::null_mut();
        let mut f_chip_sel = std::ptr::null_mut();
        let mut f_emoji = std::ptr::null_mut();
        let mut f_emoji_sel = std::ptr::null_mut();
        gdiplus::GdipCreateFont(family, px(14.5), 0, gdiplus::UNIT_PIXEL, &mut f_chip);
        gdiplus::GdipCreateFont(family, px(14.5), 1, gdiplus::UNIT_PIXEL, &mut f_chip_sel);
        if !emoji_family.is_null() {
            gdiplus::GdipCreateFont(emoji_family, px(14.5), 0, gdiplus::UNIT_PIXEL, &mut f_emoji);
            gdiplus::GdipCreateFont(emoji_family, px(14.5), 1, gdiplus::UNIT_PIXEL, &mut f_emoji_sel);
        }
        let pick_font = |text: &str, sel: bool| {
            if has_emoji_glyph(text) && !f_emoji.is_null() {
                if sel && !f_emoji_sel.is_null() { f_emoji_sel } else { f_emoji }
            } else if sel {
                f_chip_sel
            } else {
                f_chip
            }
        };
        let fmt_center = make_fmt(gdiplus::ALIGN_CENTER, gdiplus::ALIGN_CENTER, gdiplus::FMT_FLAG_NO_WRAP, false);

        let mut chips: Vec<(f32, f32, HitId, String)> = Vec::with_capacity(4);
        let mut x = pad_x;
        let mut pill_w = pad_x * 2.0;
        for (i, word) in candidates.iter().take(3).enumerate() {
            let mf = pick_font(word, i == selected_idx);
            let (tw, _) = gdiplus::measure_str(s_g, word, mf, fmt_center, 400.0);
            let cw = tw + px(26.0);
            chips.push((x, cw, HitId::SuggestChip(i), word.clone()));
            x += cw + gap;
            pill_w = x - gap + pad_x;
        }
        if is_typo && !original.contains(' ') && original.len() >= 2 {
            let add_label = format_add_label(original);
            let (aw, _) = gdiplus::measure_str(s_g, &add_label, f_chip, fmt_center, 300.0);
            let ax = x + px(4.0);
            let cw = aw + px(22.0);
            chips.push((ax, cw, HitId::AddWord, add_label));
            pill_w = ax + cw + pad_x;
        }

        gdiplus::GdipDeleteGraphics(s_g);
        gdiplus::GdipDisposeImage(s_bmp);
        DeleteObject(s_dib);

        let pill_wi = pill_w.ceil() as i32;
        let pill_hi = pill_h.ceil() as i32;
        let win_w = pill_wi + shadow_pad * 2;
        let win_h = pill_hi + shadow_pad * 2;
        let (dib, gdip_bmp, g) = new_dib_canvas(mem_dc, win_w, win_h);
        let old_bmp = SelectObject(mem_dc, dib);
        gdiplus::GdipGraphicsClear(g, 0x0000_0000);

        let ox = shadow_pad as f32;
        let oy = shadow_pad as f32;
        gdiplus::paint_surface(g, ox, oy, pill_w, pill_h, pill_h * 0.5, glass.dark, false);

        let (active_fill, active_rim, hover_fill, text_active, text_muted, text_add) = if glass.dark {
            (argb(40, 0xFFFFFF), argb(34, 0xFFFFFF), argb(20, 0xFFFFFF), argb(255, 0xFFFFFF), argb(205, 0xFFFFFF), argb(168, 0xFFFFFF))
        } else {
            (argb(22, 0x000000), argb(18, 0x000000), argb(11, 0x000000), argb(245, 0x111111), argb(175, 0x000000), argb(138, 0x000000))
        };

        let mut hits = Vec::with_capacity(chips.len());
        for (hi, (cx, cw, id, label)) in chips.into_iter().enumerate() {
            let is_hov = hover_idx == Some(hi);
            let rx = ox + cx;
            let ry = oy + pad_y;
            let t_rect = gdiplus::RectF { x: rx, y: ry - px(0.5), width: cw, height: chip_h };
            match id {
                HitId::SuggestChip(ci) => {
                    let is_sel = ci == selected_idx;
                    if is_sel {
                        // iOS 26 floating translucent lens thumb inside the glass capsule.
                        gdiplus::fill_round(g, rx, ry, cw, chip_h, chip_h * 0.5, active_fill);
                        gdiplus::stroke_round(g, rx + 0.5, ry + 0.5, cw - 1.0, chip_h - 1.0, (chip_h - 1.0) * 0.5, active_rim, 1.0);
                    } else if is_hov {
                        gdiplus::fill_round(g, rx, ry, cw, chip_h, chip_h * 0.5, hover_fill);
                    }
                    let df = pick_font(&label, is_sel);
                    gdiplus::draw_str(g, &label, df, fmt_center, t_rect, if is_sel || is_hov { text_active } else { text_muted });
                }
                HitId::AddWord => {
                    if is_hov {
                        gdiplus::fill_round(g, rx, ry, cw, chip_h, chip_h * 0.5, hover_fill);
                    }
                    gdiplus::draw_str(g, &label, f_chip, fmt_center, t_rect, if is_hov { text_active } else { text_add });
                }
                _ => {}
            }
            hits.push(HitRect {
                rc: RECT {
                    left: rx.floor() as i32,
                    top: ry.floor() as i32,
                    right: (rx + cw).ceil() as i32,
                    bottom: (ry + chip_h).ceil() as i32,
                },
                id,
            });
        }

        let word_shift = ((original.chars().count().min(12) as f32) * 7.2 * scale).round() as i32;
        let (px_pos, py_pos) = clamp_to_monitor(
            anchor_x, anchor_y, caret_h, pill_wi, pill_hi,
            word_shift + px(4.0).round() as i32, px(10.0).round() as i32,
        );
        let dst_pt = POINT { x: px_pos - shadow_pad, y: py_pos - shadow_pad };
        let src_pt = POINT { x: 0, y: 0 };
        let wnd_sz = SIZE { cx: win_w, cy: win_h };
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(pill_hwnd, screen_dc, &dst_pt, &wnd_sz, mem_dc, &src_pt, 0, &bf, ULW_ALPHA);
        SetWindowPos(
            pill_hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        gdiplus::GdipDeleteStringFormat(fmt_center);
        gdiplus::GdipDeleteFont(f_chip);
        gdiplus::GdipDeleteFont(f_chip_sel);
        if !f_emoji.is_null() {
            gdiplus::GdipDeleteFont(f_emoji);
        }
        if !f_emoji_sel.is_null() {
            gdiplus::GdipDeleteFont(f_emoji_sel);
        }
        if !emoji_family.is_null() {
            gdiplus::GdipDeleteFontFamily(emoji_family);
        }
        gdiplus::GdipDeleteFontFamily(family);
        gdiplus::GdipDeleteGraphics(g);
        gdiplus::GdipDisposeImage(gdip_bmp);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(dib);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        hits
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn render_card_layered(
    card_hwnd: HWND,
    ask_host_hwnd: HWND,
    edit_hwnd: HWND,
    has_selection: bool,
    anchor_x: i32,
    anchor_y: i32,
    caret_h: i32,
    active_mode: Option<&str>,
    ask_open: bool,
    loading: bool,
    result: &str,
    note: &str,
    error: &str,
    applied: bool,
    glass: GlassTheme,
    scale: f32,
    hover_idx: Option<usize>,
    focus_edit: bool,
) -> Vec<HitRect> {
    if card_hwnd.is_null() {
        return Vec::new();
    }
    let px = |v: f32| v * scale;
    let shadow_pad = px(14.0).ceil() as i32;
    let card_w = px(420.0);
    let pad = px(12.0);
    let inner_w = card_w - pad * 2.0;
    let bar_h = px(33.0);
    let close_w = px(30.0);
    let btn_gap = px(4.0);
    let btn_w = (inner_w - close_w - btn_gap * 4.0) / 4.0;
    let card_r = px(14.0);

    unsafe {
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let (s_dib, s_bmp, s_g) = new_dib_canvas(mem_dc, 1, 1);

        let family_name = wide("Segoe UI");
        let mut family = std::ptr::null_mut();
        gdiplus::GdipCreateFontFamilyFromName(family_name.as_ptr(), std::ptr::null_mut(), &mut family);
        let mut f_btn = std::ptr::null_mut();
        let mut f_btn_sel = std::ptr::null_mut();
        let mut f_body = std::ptr::null_mut();
        let mut f_note = std::ptr::null_mut();
        let mut f_close = std::ptr::null_mut();
        gdiplus::GdipCreateFont(family, px(13.5), 0, gdiplus::UNIT_PIXEL, &mut f_btn);
        gdiplus::GdipCreateFont(family, px(13.5), 1, gdiplus::UNIT_PIXEL, &mut f_btn_sel);
        gdiplus::GdipCreateFont(family, px(14.5), 0, gdiplus::UNIT_PIXEL, &mut f_body);
        gdiplus::GdipCreateFont(family, px(12.0), 0, gdiplus::UNIT_PIXEL, &mut f_note);
        gdiplus::GdipCreateFont(family, px(17.0), 0, gdiplus::UNIT_PIXEL, &mut f_close);

        let fmt_center = make_fmt(gdiplus::ALIGN_CENTER, gdiplus::ALIGN_CENTER, gdiplus::FMT_FLAG_NO_WRAP, false);
        let fmt_left = make_fmt(gdiplus::ALIGN_NEAR, gdiplus::ALIGN_CENTER, gdiplus::FMT_FLAG_NO_WRAP, true);
        let fmt_wrap = make_fmt(gdiplus::ALIGN_NEAR, gdiplus::ALIGN_NEAR, 0, false);

        // Compute dynamic card height before creating final bitmap.
        let mut y = pad + bar_h;
        let ask_y = if ask_open {
            y += px(10.0);
            let ay = y;
            y += px(38.0);
            Some(ay)
        } else {
            None
        };

        let mut content_h = 0.0f32;
        let mut box_y = 0.0f32;
        let mut note_y = 0.0f32;
        let mut footer_btn: Option<(f32, f32, f32, HitId, &'static str)> = None;
        let text_max_w = inner_w - px(8.0);

        if loading {
            y += px(10.0);
            box_y = y;
            content_h = px(38.0);
            y += content_h;
        } else if !error.is_empty() {
            y += px(10.0);
            box_y = y;
            let (_, th) = gdiplus::measure_str(s_g, error, f_body, fmt_wrap, text_max_w);
            content_h = (th + px(18.0)).clamp(px(36.0), px(110.0));
            y += content_h;
            if error.contains("API key") {
                y += px(8.0);
                let sw = px(82.0);
                let sh = px(30.0);
                footer_btn = Some((card_w - pad - sw, y, sw, HitId::OpenSettings, "Settings"));
                y += sh;
            }
        } else if !result.is_empty() {
            y += px(10.0);
            box_y = y;
            let (_, rh) = gdiplus::measure_str(s_g, result, f_body, fmt_wrap, text_max_w);
            content_h = (rh + px(18.0)).clamp(px(38.0), px(165.0));
            y += content_h;
            if !note.is_empty() {
                y += px(4.0);
                note_y = y;
                y += px(18.0);
            }
            y += px(10.0);
            let aw = px(78.0);
            let ah = px(31.0);
            let (id, label) = if applied {
                (HitId::Undo, "Undo")
            } else if has_selection {
                (HitId::Apply, "Apply")
            } else {
                (HitId::Apply, "Insert")
            };
            footer_btn = Some((card_w - pad - aw, y, aw, id, label));
            y += ah;
        }

        gdiplus::GdipDeleteGraphics(s_g);
        gdiplus::GdipDisposeImage(s_bmp);
        DeleteObject(s_dib);

        let card_h = y + pad;
        let card_wi = card_w.ceil() as i32;
        let card_hi = card_h.ceil() as i32;
        let win_w = card_wi + shadow_pad * 2;
        let win_h = card_hi + shadow_pad * 2;
        let (dib, gdip_bmp, g) = new_dib_canvas(mem_dc, win_w, win_h);
        let old_bmp = SelectObject(mem_dc, dib);
        gdiplus::GdipGraphicsClear(g, 0x0000_0000);

        let ox = shadow_pad as f32;
        let oy = shadow_pad as f32;
        gdiplus::paint_surface(g, ox, oy, card_w, card_h, card_r, glass.dark, true);

        let (active_fill, hover_fill, well_fill, divider_col, text_hi, text_mid, text_muted, pri_fill, pri_hov, pri_fg) = if glass.dark {
            (
                argb(30, 0xFFFFFF),
                argb(16, 0xFFFFFF),
                argb(255, 0x222222),
                argb(22, 0xFFFFFF),
                argb(252, 0xFAFAFA),
                argb(188, 0xFFFFFF),
                argb(145, 0xFFFFFF),
                argb(255, 0xF2F2F2),
                argb(255, 0xFFFFFF),
                argb(255, 0x111111),
            )
        } else {
            (
                argb(18, 0x000000),
                argb(10, 0x000000),
                argb(255, 0xF2F2F2),
                argb(20, 0x000000),
                argb(250, 0x111111),
                argb(165, 0x000000),
                argb(122, 0x000000),
                argb(255, 0x141414),
                argb(255, 0x2A2A2A),
                argb(255, 0xFFFFFF),
            )
        };

        let mut hits = Vec::with_capacity(8);
        if has_selection {
            let mut bx = pad;
            for (id, label) in [
                ("fix", "Fix"),
                ("natural", "Natural"),
                ("shorten", "Shorten"),
                ("custom", "Ask AI"),
            ] {
                let hi = hits.len();
                let is_hov = hover_idx == Some(hi);
                let is_active = active_mode == Some(id) || (id == "custom" && ask_open);
                let rx = ox + bx;
                let ry = oy + pad;
                if is_active {
                    gdiplus::fill_round(g, rx, ry, btn_w, bar_h, px(9.0), active_fill);
                } else if is_hov {
                    gdiplus::fill_round(g, rx, ry, btn_w, bar_h, px(9.0), hover_fill);
                }
                let r = gdiplus::RectF { x: rx, y: ry - px(0.5), width: btn_w, height: bar_h };
                let df = if is_active { f_btn_sel } else { f_btn };
                gdiplus::draw_str(g, label, df, fmt_center, r, if is_active || is_hov { text_hi } else { text_mid });
                hits.push(HitRect {
                    rc: RECT { left: rx.floor() as i32, top: ry.floor() as i32, right: (rx + btn_w).ceil() as i32, bottom: (ry + bar_h).ceil() as i32 },
                    id: HitId::Action(id.into()),
                });
                bx += btn_w + btn_gap;
            }
        } else {
            let r = gdiplus::RectF { x: ox + pad + px(4.0), y: oy + pad - px(0.5), width: inner_w - close_w - px(8.0), height: bar_h };
            gdiplus::draw_str(g, "Ask AI", f_btn_sel, fmt_left, r, text_hi);
        }

        // Close button (×)
        {
            let hi = hits.len();
            let is_hov = hover_idx == Some(hi);
            let rx = ox + card_w - pad - close_w;
            let ry = oy + pad;
            if is_hov {
                gdiplus::fill_round(g, rx, ry, close_w, bar_h, px(9.0), hover_fill);
            }
            let r = gdiplus::RectF { x: rx, y: ry - px(1.5), width: close_w, height: bar_h };
            gdiplus::draw_str(g, "×", f_close, fmt_center, r, if is_hov { text_hi } else { text_muted });
            hits.push(HitRect {
                rc: RECT { left: rx.floor() as i32, top: ry.floor() as i32, right: (rx + close_w).ceil() as i32, bottom: (ry + bar_h).ceil() as i32 },
                id: HitId::Close,
            });
        }

        // Flat Ask AI input bar + Go button
        let mut ask_host_rect: Option<(i32, i32, i32, i32)> = None;
        if let Some(ay) = ask_y {
            let eh = px(38.0);
            let go_w = px(52.0);
            let go_h = px(28.0);
            let rx = ox + pad;
            let ry = oy + ay;
            gdiplus::fill_round(g, rx, ry, inner_w, eh, px(10.0), well_fill);

            let gx = rx + inner_w - go_w - px(5.0);
            let gy = ry + (eh - go_h) * 0.5;
            let hi = hits.len();
            let is_hov = hover_idx == Some(hi);
            gdiplus::fill_round(g, gx, gy, go_w, go_h, px(8.0), if is_hov { pri_hov } else { pri_fill });
            let gr = gdiplus::RectF { x: gx, y: gy - px(0.5), width: go_w, height: go_h };
            gdiplus::draw_str(g, "Go", f_btn_sel, fmt_center, gr, pri_fg);
            hits.push(HitRect {
                rc: RECT { left: gx.floor() as i32, top: gy.floor() as i32, right: (gx + go_w).ceil() as i32, bottom: (gy + go_h).ceil() as i32 },
                id: HitId::AskGo,
            });

            ask_host_rect = Some((
                (pad + px(12.0)).round() as i32,
                (ay + px(8.0)).round() as i32,
                (inner_w - go_w - px(24.0)).round() as i32,
                px(22.0).round() as i32,
            ));
        }

        // Clean borderless result/thinking/error section separated by a single 1px hairline (no card-in-card).
        if content_h > 0.0 {
            let rx = ox + pad;
            let ry = oy + box_y;
            gdiplus::draw_hline(g, rx, rx + inner_w, ry, divider_col);
            if loading {
                let r = gdiplus::RectF { x: rx + px(4.0), y: ry + px(2.0), width: text_max_w, height: content_h };
                gdiplus::draw_str(g, "Thinking…", f_body, fmt_left, r, text_muted);
            } else if !error.is_empty() {
                let r = gdiplus::RectF { x: rx + px(4.0), y: ry + px(11.0), width: text_max_w, height: content_h - px(14.0) };
                gdiplus::draw_str(g, error, f_body, fmt_wrap, r, text_mid);
            } else if !result.is_empty() {
                let r = gdiplus::RectF { x: rx + px(4.0), y: ry + px(11.0), width: text_max_w, height: content_h - px(14.0) };
                gdiplus::draw_str(g, result, f_body, fmt_wrap, r, text_hi);
            }
        }

        if !note.is_empty() && note_y > 0.0 {
            let r = gdiplus::RectF { x: ox + pad + px(4.0), y: oy + note_y, width: inner_w - px(8.0), height: px(18.0) };
            gdiplus::draw_str(g, note, f_note, fmt_left, r, text_muted);
        }

        if let Some((fx, fy, fw, id, label)) = footer_btn {
            let fh = px(31.0);
            let rx = ox + fx;
            let ry = oy + fy;
            let hi = hits.len();
            let is_hov = hover_idx == Some(hi);
            let is_primary = matches!(id, HitId::Apply);
            let fill = if is_primary {
                if is_hov { pri_hov } else { pri_fill }
            } else if is_hov {
                active_fill
            } else {
                hover_fill
            };
            let fg = if is_primary { pri_fg } else { text_hi };
            gdiplus::fill_round(g, rx, ry, fw, fh, px(9.0), fill);
            let r = gdiplus::RectF { x: rx, y: ry - px(0.5), width: fw, height: fh };
            let df = if is_primary { f_btn_sel } else { f_btn };
            gdiplus::draw_str(g, label, df, fmt_center, r, fg);
            hits.push(HitRect {
                rc: RECT { left: rx.floor() as i32, top: ry.floor() as i32, right: (rx + fw).ceil() as i32, bottom: (ry + fh).ceil() as i32 },
                id,
            });
        }

        let (px_pos, py_pos) = clamp_to_monitor(
            anchor_x, anchor_y, caret_h, card_wi, card_hi,
            px(12.0).round() as i32, px(12.0).round() as i32,
        );
        let dst_pt = POINT { x: px_pos - shadow_pad, y: py_pos - shadow_pad };
        let src_pt = POINT { x: 0, y: 0 };
        let wnd_sz = SIZE { cx: win_w, cy: win_h };
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(card_hwnd, screen_dc, &dst_pt, &wnd_sz, mem_dc, &src_pt, 0, &bf, ULW_ALPHA);
        SetWindowPos(
            card_hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        if let Some((lx, ly, lw, lh)) = ask_host_rect {
            if !ask_host_hwnd.is_null() {
                if !edit_hwnd.is_null() {
                    MoveWindow(edit_hwnd, 0, 0, lw.max(20), lh.max(16), 1);
                }
                let swp_flags = if focus_edit {
                    SWP_SHOWWINDOW
                } else {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                };
                // Keep ask_host_hwnd strictly ABOVE card_hwnd in the TOPMOST band so clicks
                // and focus always reach the EDIT control instead of the layered glass card.
                SetWindowPos(
                    ask_host_hwnd,
                    HWND_TOPMOST,
                    px_pos + lx,
                    py_pos + ly,
                    lw.max(20),
                    lh.max(16),
                    swp_flags,
                );
                if focus_edit {
                    let router = STATE.get().and_then(|s| s.lock().ok()).map(|g| g.hwnd).unwrap_or(0);
                    if router != 0 {
                        PostMessageW(router as HWND, WM_FOCUS_EDIT, 0, 0);
                    }
                }
            }
        } else if !ask_host_hwnd.is_null() {
            ShowWindow(ask_host_hwnd, SW_HIDE);
        }

        gdiplus::GdipDeleteStringFormat(fmt_center);
        gdiplus::GdipDeleteStringFormat(fmt_left);
        gdiplus::GdipDeleteStringFormat(fmt_wrap);
        gdiplus::GdipDeleteFont(f_btn);
        gdiplus::GdipDeleteFont(f_btn_sel);
        gdiplus::GdipDeleteFont(f_body);
        gdiplus::GdipDeleteFont(f_note);
        gdiplus::GdipDeleteFont(f_close);
        gdiplus::GdipDeleteFontFamily(family);
        gdiplus::GdipDeleteGraphics(g);
        gdiplus::GdipDisposeImage(gdip_bmp);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(dib);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        hits
    }
}

#[cfg(windows)]
fn redraw_pill_from_state() {
    let Some(st) = STATE.get() else { return };
    let snap = st.lock().ok().and_then(|g| {
        if let OverlayMode::Suggest { ref original, ref candidates, selected_idx, is_typo, anchor_x, anchor_y, caret_h } = g.mode {
            Some((g.pill_hwnd as HWND, original.clone(), candidates.clone(), selected_idx, is_typo, anchor_x, anchor_y, caret_h, g.theme.clone(), g.scale, g.hover_idx))
        } else {
            None
        }
    });
    if let Some((pill_hwnd, original, candidates, selected_idx, is_typo, ax, ay, ch, theme, scale, hover)) = snap {
        let hits = render_pill_layered(pill_hwnd, &original, &candidates, selected_idx, is_typo, ax, ay, ch, resolve_glass(&theme), scale, hover);
        if let Ok(mut g) = st.lock() {
            g.hits = hits;
        }
    }
}

#[cfg(windows)]
fn redraw_card_from_state(focus_edit: bool) {
    let Some(st) = STATE.get() else { return };
    let snap = st.lock().ok().and_then(|g| {
        if let OverlayMode::Select { ref text, anchor_x, anchor_y, caret_h, ref active_mode, ask_open, loading, ref result, ref note, ref error, applied, .. } = g.mode {
            Some((
                g.card_hwnd as HWND, g.ask_host_hwnd as HWND, g.edit_hwnd as HWND,
                !text.trim().is_empty(),
                anchor_x, anchor_y, caret_h, active_mode.clone(), ask_open, loading,
                result.clone(), note.clone(), error.clone(), applied,
                g.theme.clone(), g.scale, g.hover_idx,
            ))
        } else {
            None
        }
    });
    if let Some((card_hwnd, ask_host_hwnd, edit_hwnd, has_selection, ax, ay, ch, active_mode, ask_open, loading, result, note, error, applied, theme, scale, hover)) = snap {
        let hits = render_card_layered(
            card_hwnd, ask_host_hwnd, edit_hwnd, has_selection, ax, ay, ch,
            active_mode.as_deref(), ask_open, loading, &result, &note, &error, applied,
            resolve_glass(&theme), scale, hover, focus_edit,
        );
        if let Ok(mut g) = st.lock() {
            g.hits = hits;
        }
    }
}

#[cfg(windows)]
fn sync_and_layout(focus_edit: bool) {
    let Some(st) = STATE.get() else { return };
    let (mode, theme, pill_hwnd, card_hwnd, ask_host_hwnd, edit_hwnd) = {
        let Ok(g) = st.lock() else { return };
        (g.mode.clone(), g.theme.clone(), g.pill_hwnd as HWND, g.card_hwnd as HWND, g.ask_host_hwnd as HWND, g.edit_hwnd as HWND)
    };
    let glass = resolve_glass(&theme);
    if let Ok(mut g) = st.lock() {
        if g.edit_bg_brush != 0 {
            unsafe { DeleteObject(g.edit_bg_brush as _); }
        }
        g.edit_bg_brush = unsafe { CreateSolidBrush(glass.edit_bg) as isize };
    }
    match mode {
        OverlayMode::Hidden => unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::KillTimer;
            IS_VISIBLE.store(false, std::sync::atomic::Ordering::Relaxed);
            let router = ROUTER_HWND.load(std::sync::atomic::Ordering::Relaxed);
            if router != 0 {
                KillTimer(router as HWND, TIMER_FG_WATCH);
            }
            if !pill_hwnd.is_null() { ShowWindow(pill_hwnd, SW_HIDE); }
            if !card_hwnd.is_null() { ShowWindow(card_hwnd, SW_HIDE); }
            if !ask_host_hwnd.is_null() { ShowWindow(ask_host_hwnd, SW_HIDE); }
            if !edit_hwnd.is_null() { SetWindowTextW(edit_hwnd, wide("").as_ptr()); }
            if let Ok(mut g) = st.lock() {
                g.tracking_pill = false;
                g.tracking_card = false;
                g.hover_idx = None;
                g.hits.clear();
            }
        },
        OverlayMode::Suggest { .. } => {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetTimer};
                IS_VISIBLE.store(true, std::sync::atomic::Ordering::Relaxed);
                SUGGEST_FG_HWND.store(
                    GetForegroundWindow() as isize,
                    std::sync::atomic::Ordering::Relaxed,
                );
                let router = ROUTER_HWND.load(std::sync::atomic::Ordering::Relaxed);
                if router != 0 {
                    SetTimer(router as HWND, TIMER_FG_WATCH, 350, None);
                }
                if !card_hwnd.is_null() { ShowWindow(card_hwnd, SW_HIDE); }
                if !ask_host_hwnd.is_null() { ShowWindow(ask_host_hwnd, SW_HIDE); }
            }
            redraw_pill_from_state();
        }
        OverlayMode::Select { .. } => {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::KillTimer;
                IS_VISIBLE.store(true, std::sync::atomic::Ordering::Relaxed);
                let router = ROUTER_HWND.load(std::sync::atomic::Ordering::Relaxed);
                if router != 0 {
                    KillTimer(router as HWND, TIMER_FG_WATCH);
                }
                if !pill_hwnd.is_null() { ShowWindow(pill_hwnd, SW_HIDE); }
                if focus_edit && !edit_hwnd.is_null() {
                    SetWindowTextW(edit_hwnd, wide("").as_ptr());
                }
            }
            redraw_card_from_state(focus_edit);
        }
    }
}

#[cfg(windows)]
fn handle_click(hit: HitId) {
    let Some(st) = STATE.get() else { return };
    let mut action_to_emit: Option<OverlayAction> = None;
    let mut need_sync = false;
    let mut focus_edit = false;

    // Read edit text BEFORE locking STATE (GetWindowTextW sends synchronous WM_GETTEXT).
    let pending_prompt = if matches!(hit, HitId::AskGo) {
        let eh = st.lock().ok().map(|g| g.edit_hwnd).unwrap_or(0);
        if eh != 0 {
            Some(get_edit_text(eh as HWND).trim().to_string())
        } else {
            None
        }
    } else {
        None
    };

    if let Ok(mut g) = st.lock() {
        match hit {
            HitId::SuggestChip(idx) => {
                if let OverlayMode::Suggest { ref original, ref candidates, .. } = g.mode {
                    if let Some(repl) = candidates.get(idx).cloned() {
                        action_to_emit = Some(OverlayAction::AcceptSuggest { original: original.clone(), replacement: repl });
                        g.mode = OverlayMode::Hidden;
                        need_sync = true;
                    }
                }
            }
            HitId::AddWord => {
                if let OverlayMode::Suggest { ref original, .. } = g.mode {
                    action_to_emit = Some(OverlayAction::AddWord { word: original.clone() });
                    g.mode = OverlayMode::Hidden;
                    need_sync = true;
                }
            }
            HitId::Action(mode_id) => {
                if let OverlayMode::Select { ref text, ref mut active_mode, ref mut ask_open, ref mut loading, ref mut result, ref mut note, ref mut error, ref mut applied, .. } = g.mode {
                    if mode_id == "custom" {
                        *active_mode = Some("custom".into());
                        *ask_open = true;
                        error.clear();
                        *applied = false;
                        focus_edit = true;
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
                        action_to_emit = Some(OverlayAction::RunAi { mode: mode_id, text: text.clone(), custom_prompt: None });
                    }
                }
            }
            HitId::AskGo => {
                if let Some(prompt) = pending_prompt.filter(|p| !p.is_empty()) {
                    if let OverlayMode::Select { ref text, ref mut loading, ref mut result, ref mut note, ref mut error, ref mut applied, .. } = g.mode {
                        *loading = true;
                        result.clear();
                        note.clear();
                        error.clear();
                        *applied = false;
                        need_sync = true;
                        action_to_emit = Some(OverlayAction::RunAi { mode: "custom".into(), text: text.clone(), custom_prompt: Some(prompt) });
                    }
                }
            }
            HitId::Apply => {
                if let OverlayMode::Select { hwnd: target, ref result, ref mut applied, .. } = g.mode {
                    if !result.is_empty() {
                        *applied = true;
                        need_sync = true;
                        action_to_emit = Some(OverlayAction::ApplyText { hwnd: target, text: result.clone() });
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
        sync_and_layout(focus_edit);
    }
    if let Some(act) = action_to_emit {
        let cb = st.lock().ok().map(|g| g.on_action.clone());
        if let Some(cb) = cb {
            std::thread::spawn(move || cb(act));
        }
    }
}

#[cfg(windows)]
unsafe fn handle_layered_mouse(hwnd: HWND, msg: u32, lparam: LPARAM, is_pill: bool) -> bool {
    const WM_MOUSELEAVE: u32 = 0x02A3;
    let Some(st) = STATE.get() else { return false };
    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let changed = if let Ok(mut g) = st.lock() {
                let tracking = if is_pill { &mut g.tracking_pill } else { &mut g.tracking_card };
                if !*tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    *tracking = true;
                }
                let next = g.hits.iter().position(|h| x >= h.rc.left && x <= h.rc.right && y >= h.rc.top && y <= h.rc.bottom);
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
                if is_pill { redraw_pill_from_state(); } else { redraw_card_from_state(false); }
            }
            true
        }
        WM_MOUSELEAVE => {
            let changed = if let Ok(mut g) = st.lock() {
                if is_pill { g.tracking_pill = false; } else { g.tracking_card = false; }
                g.hover_idx.take().is_some()
            } else {
                false
            };
            if changed {
                if is_pill { redraw_pill_from_state(); } else { redraw_card_from_state(false); }
            }
            true
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = st.lock().ok().and_then(|g| {
                g.hits.iter().find(|h| x >= h.rc.left && x <= h.rc.right && y >= h.rc.top && y <= h.rc.bottom).map(|h| h.id.clone())
            });
            if let Some(id) = hit {
                handle_click(id);
            }
            true
        }
        _ => false,
    }
}

#[cfg(windows)]
unsafe extern "system" fn pill_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if handle_layered_mouse(hwnd, msg, lparam, true) {
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
unsafe extern "system" fn card_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if handle_layered_mouse(hwnd, msg, lparam, false) {
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
unsafe extern "system" fn ask_host_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            if let Some(st) = STATE.get() {
                if let Ok(g) = st.try_lock() {
                    if g.edit_bg_brush != 0 {
                        let mut rc: RECT = std::mem::zeroed();
                        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                        windows_sys::Win32::Graphics::Gdi::FillRect(wparam as HDC, &rc, g.edit_bg_brush as _);
                        return 1;
                    }
                }
            }
            0
        }
        WM_CTLCOLOREDIT => {
            if let Some(st) = STATE.get() {
                if let Ok(g) = st.try_lock() {
                    let glass = resolve_glass(&g.theme);
                    let hdc = wparam as HDC;
                    SetTextColor(hdc, glass.edit_fg);
                    SetBkColor(hdc, glass.edit_bg);
                    return g.edit_bg_brush as LRESULT;
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(windows)]
unsafe extern "system" fn host_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SYNC_STATE => {
            sync_and_layout(wparam != 0);
            0
        }
        WM_FORCE_HIDE => {
            if let Some(st) = STATE.get() {
                if let Ok(mut g) = st.lock() {
                    g.mode = OverlayMode::Hidden;
                    g.hover_idx = None;
                    g.hits.clear();
                }
            }
            sync_and_layout(false);
            0
        }
        windows_sys::Win32::UI::WindowsAndMessaging::WM_TIMER => {
            if wparam == TIMER_FG_WATCH {
                use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
                let cur_fg = GetForegroundWindow() as isize;
                let orig_fg = SUGGEST_FG_HWND.load(std::sync::atomic::Ordering::Relaxed);
                if cur_fg != 0 && orig_fg != 0 && cur_fg != orig_fg {
                    if let Some(st) = STATE.get() {
                        if let Ok(mut g) = st.lock() {
                            if matches!(g.mode, OverlayMode::Suggest { .. }) {
                                g.mode = OverlayMode::Hidden;
                                g.hover_idx = None;
                                g.hits.clear();
                            }
                        }
                    }
                    sync_and_layout(false);
                }
            }
            0
        }
        WM_FOCUS_EDIT => {
            if let Some(st) = STATE.get() {
                let (ah, eh) = st
                    .try_lock()
                    .map(|g| (g.ask_host_hwnd, g.edit_hwnd))
                    .unwrap_or((0, 0));
                if ah != 0 {
                    SetWindowPos(
                        ah as HWND,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    );
                    SetForegroundWindow(ah as HWND);
                }
                if eh != 0 {
                    SetFocus(eh as HWND);
                }
            }
            0
        }
        WM_EDIT_SUBMIT => {
            handle_click(HitId::AskGo);
            0
        }
        WM_EDIT_ESCAPE => {
            handle_click(HitId::Close);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(not(windows))]
pub fn start_overlay<F>(_initial_theme: String, _on_action: F)
where
    F: Fn(OverlayAction) + Send + Sync + 'static,
{}
#[cfg(not(windows))]
pub fn overlay_hwnd() -> isize { 0 }
#[cfg(not(windows))]
pub fn pill_hwnd() -> isize { 0 }
#[cfg(not(windows))]
pub fn card_hwnd() -> isize { 0 }
#[cfg(not(windows))]
pub fn ask_hwnd() -> isize { 0 }
#[cfg(not(windows))]
pub fn set_theme(_theme: &str) {}
#[cfg(not(windows))]
pub fn show_suggest(_o: String, _c: Vec<String>, _is_typo: bool, _x: i32, _y: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn set_suggest_index(_idx: usize) {}
#[cfg(not(windows))]
pub fn show_select(_t: String, _hwnd: isize, _x: i32, _y: i32, _h: i32) {}
#[cfg(not(windows))]
pub fn set_ai_result(_r: Result<(String, Option<String>), String>) {}
#[cfg(not(windows))]
pub fn is_visible() -> bool { false }
#[cfg(not(windows))]
pub fn hide_fast() {}
#[cfg(not(windows))]
pub fn hide() {}
