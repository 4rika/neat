use crate::config::AppConfig;
use crate::dict::{Dictionary, Suggestion};
use crate::win_overlay;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestPayload {
    pub visible: bool,
    pub original: String,
    pub candidates: Vec<String>,
    pub confident: bool,
    pub is_typo: bool,
    pub x: i32,
    pub y: i32,
    pub caret_h: i32,
}

#[derive(Debug, Clone)]
pub enum HookEvent {
    Suggest { payload: SuggestPayload, seq: u64 },
    SelectIndex(usize),
    HideSuggest,
    SelectAll { hwnd: isize, x: i32, y: i32, caret_h: i32, release_alt: bool, allow_compose: bool, seq: u64 },
    InspectSelection { seq: u64 },
    DismissAll,
    AcceptCurrent { original: String, replacement: String },
    AutoFix { original: String, replacement: String, delim: char },
    RevertAutoFix { original: String, replacement: String, delim: char },
    FlushLearned(String),
    AiLearn { sentence: String, unknowns: Vec<String> },
}

pub struct SharedHookState {
    pub config: AppConfig,
    pub dict: Dictionary,
    pub current_word: String,
    pub prev_word: Option<String>,
    /// Recent words separated by spaces on the current line so Backspace across a space stays in sync.
    pub line_words: Vec<String>,
    pub just_spaced: bool,
    pub active_suggestion: Option<Suggestion>,
    pub selected_idx: usize,
    pub user_picked_pill: bool,
    pub last_autofix: Option<(String, String, char)>,
    pub select_open: bool,
    pub own_pid: u32,
    pub last_fg: isize,
    pub recent_words: Vec<String>,
    pub unknown_words: Vec<String>,
    pub last_ai_learn: Instant,
    pub blocked_apps_lower: Vec<String>,
}

static HOOK_STATE: OnceLock<Arc<Mutex<SharedHookState>>> = OnceLock::new();
static HOOK_TX: OnceLock<Sender<HookEvent>> = OnceLock::new();
static SUGGEST_SEQ: AtomicU64 = AtomicU64::new(0);
static SELECT_ALL_GEN: AtomicU64 = AtomicU64::new(0);
static LAST_HOOK_TICK: AtomicU32 = AtomicU32::new(0);
static BLOCKED_APPS_VER: AtomicU64 = AtomicU64::new(1);

pub fn bump_blocked_apps_version() {
    BLOCKED_APPS_VER.fetch_add(1, Ordering::Relaxed);
}

#[cfg(windows)]
fn tick_count() -> u32 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    unsafe { GetTickCount() }
}
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static PILL_HWND: AtomicIsize = AtomicIsize::new(0);
static CARD_HWND: AtomicIsize = AtomicIsize::new(0);
static ASK_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_ACTIVE_EXE: OnceLock<Mutex<String>> = OnceLock::new();

pub fn last_active_exe() -> String {
    LAST_ACTIVE_EXE
        .get()
        .and_then(|m| m.lock().ok())
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn set_overlay_hwnd(hwnd: isize) {
    OVERLAY_HWND.store(hwnd, Ordering::Relaxed);
}

pub fn set_pill_hwnd(hwnd: isize) {
    PILL_HWND.store(hwnd, Ordering::Relaxed);
}

pub fn set_card_hwnd(hwnd: isize) {
    CARD_HWND.store(hwnd, Ordering::Relaxed);
}

pub fn set_ask_hwnd(hwnd: isize) {
    ASK_HWND.store(hwnd, Ordering::Relaxed);
}

const BLOCKED_APPS: &[&str] = &[
    "explorer.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "wt.exe",
    "keepass.exe",
    "keepassxc.exe",
    "bitwarden.exe",
    "1password.exe",
];

pub fn start_hook<F>(config: AppConfig, on_event: F) -> Arc<Mutex<SharedHookState>>
where
    F: Fn(HookEvent, Option<String>) + Send + 'static,
{
    let mut dict = Dictionary::load();
    dict.load_extra_langs(&config.enabled_langs);
    let blocked_apps_lower = config
        .blocked_apps
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let state = Arc::new(Mutex::new(SharedHookState {
        config,
        dict,
        current_word: String::new(),
        prev_word: None,
        line_words: Vec::with_capacity(24),
        just_spaced: false,
        active_suggestion: None,
        selected_idx: 0,
        user_picked_pill: false,
        last_autofix: None,
        select_open: false,
        own_pid: std::process::id(),
        last_fg: 0,
        recent_words: Vec::with_capacity(16),
        unknown_words: Vec::with_capacity(8),
        last_ai_learn: Instant::now() - Duration::from_secs(60),
        blocked_apps_lower,
    }));

    let _ = HOOK_STATE.set(state.clone());
    let (tx, rx) = mpsc::channel::<HookEvent>();
    let _ = HOOK_TX.set(tx);

    // Worker thread executes OS calls off the hook callback with snappy non-blocking debounce
    // and short caret caching so fast typing stays smooth without hammering cross-process UIA.
    let state_for_reload = Arc::clone(&state);
    thread::spawn(move || {
        win_overlay::init_caret_thread();
        let mut pending: Option<(SuggestPayload, u64, Instant)> = None;
        let mut cached_caret: Option<(isize, (i32, i32, i32), Instant)> = None;
        let mut last_real_caret: Option<(isize, (i32, i32, i32), Instant)> = None;

        loop {
            let next_ev = if let Some((_, _, due)) = pending {
                let now = Instant::now();
                if now >= due {
                    let (mut payload, seq, _) = pending.take().unwrap();
                    if SUGGEST_SEQ.load(Ordering::Relaxed) == seq {
                        let fg = win_overlay::fg_hwnd();
                        let (x, y, h) = match cached_caret {
                            Some((h_wnd, rect, ts))
                                if h_wnd == fg && ts.elapsed() < Duration::from_millis(450) =>
                            {
                                rect
                            }
                            _ => {
                                if let Some(rect) = win_overlay::get_caret_rect() {
                                    let now = Instant::now();
                                    cached_caret = Some((fg, rect, now));
                                    last_real_caret = Some((fg, rect, now));
                                    rect
                                } else if let Some((h_wnd, rect, ts)) = last_real_caret {
                                    if h_wnd == fg && ts.elapsed() < Duration::from_secs(15) {
                                        // Keep the last real caret for this window instead of jumping to mouse.
                                        rect
                                    } else {
                                        win_overlay::get_cursor_rect()
                                    }
                                } else {
                                    win_overlay::get_cursor_rect()
                                }
                            }
                        };
                        if SUGGEST_SEQ.load(Ordering::Relaxed) == seq {
                            payload.x = x;
                            payload.y = y;
                            payload.caret_h = h;
                            on_event(HookEvent::Suggest { payload, seq }, None);
                        }
                    }
                    continue;
                }
                match rx.recv_timeout(due - now) {
                    Ok(ev) => ev,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(ev) => ev,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let prev_mtime = state_for_reload
                            .try_lock()
                            .ok()
                            .and_then(|g| g.dict.custom_mtime());
                        if let Some((mtime, raw)) = Dictionary::check_custom_file_update(prev_mtime) {
                            if let Ok(mut g) = state_for_reload.lock() {
                                g.dict.apply_custom_raw(&raw, mtime);
                            }
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            };

            match next_ev {
                HookEvent::Suggest { payload, seq } => {
                    // Snappy debounce so the popup keeps up with fast typing smoothly.
                    let delay_ms = if payload.is_typo { 28 } else { 40 };
                    pending = Some((payload, seq, Instant::now() + Duration::from_millis(delay_ms)));
                }
                HookEvent::HideSuggest => {
                    pending = None;
                    cached_caret = None;
                    on_event(next_ev, None);
                }
                HookEvent::DismissAll => {
                    pending = None;
                    cached_caret = None;
                    last_real_caret = None;
                    on_event(next_ev, None);
                }
                HookEvent::AcceptCurrent {
                    ref original,
                    ref replacement,
                } => {
                    pending = None;
                    cached_caret = None;
                    replace_typed_word(original.chars().count(), replacement, Some(' '));
                    on_event(next_ev, None);
                }
                HookEvent::AutoFix {
                    ref original,
                    ref replacement,
                    delim,
                } => {
                    pending = None;
                    cached_caret = None;
                    replace_typed_word(original.chars().count(), replacement, Some(delim));
                    on_event(next_ev, None);
                }
                HookEvent::RevertAutoFix {
                    ref original,
                    ref replacement,
                    delim,
                } => {
                    pending = None;
                    cached_caret = None;
                    let remove_len = replacement.chars().count() + 1;
                    replace_typed_word(remove_len, original, Some(delim));
                    on_event(next_ev, None);
                }
                HookEvent::SelectAll { hwnd, release_alt, allow_compose, seq, .. } => {
                    pending = None;
                    cached_caret = None;
                    let still_valid = || SELECT_ALL_GEN.load(Ordering::Relaxed) == seq;
                    if release_alt {
                        release_alt_keys();
                        thread::sleep(Duration::from_millis(30));
                    } else if !allow_compose {
                        // Wait for user to release Ctrl so we never release their physical Ctrl
                        // or hijack Ctrl+A -> Ctrl+C / Ctrl+V / Ctrl+X.
                        let wait_start = Instant::now();
                        while is_ctrl_physically_down() {
                            if !still_valid() || wait_start.elapsed() >= Duration::from_millis(400) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(15));
                        }
                        if !still_valid() || is_ctrl_physically_down() {
                            continue;
                        }
                        // Brief settle window: any immediate C/V/X/Backspace/typing aborts silently.
                        let settle_start = Instant::now();
                        while settle_start.elapsed() < Duration::from_millis(110) {
                            if !still_valid() {
                                break;
                            }
                            thread::sleep(Duration::from_millis(15));
                        }
                    } else {
                        // Explicit AI hotkey (e.g. Ctrl+Shift+A / Ctrl+Space): wait for Ctrl release.
                        let wait_start = Instant::now();
                        while is_ctrl_physically_down() {
                            if !still_valid() || wait_start.elapsed() >= Duration::from_millis(250) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(15));
                        }
                        if !still_valid() || is_ctrl_physically_down() {
                            continue;
                        }
                    }
                    if !still_valid() {
                        continue;
                    }
                    let (x, y, caret_h) = win_overlay::get_caret_or_cursor_rect();
                    let captured = capture_selected_text(Some(seq)).filter(|t| t.trim().len() >= 2);
                    if !still_valid() {
                        continue;
                    }
                    let payload_text = match captured {
                        Some(t) => Some(t),
                        None if allow_compose => Some(String::new()),
                        None => None,
                    };
                    if let Some(text) = payload_text {
                        if let Some(st) = HOOK_STATE.get() {
                            if let Ok(mut g) = st.lock() {
                                g.select_open = true;
                            }
                        }
                        on_event(
                            HookEvent::SelectAll {
                                hwnd,
                                x,
                                y,
                                caret_h,
                                release_alt,
                                allow_compose,
                                seq,
                            },
                            Some(text),
                        );
                    }
                }
                HookEvent::InspectSelection { seq } => {
                    pending = None;
                    let still_valid = || SELECT_ALL_GEN.load(Ordering::Relaxed) == seq;
                    let settle_start = Instant::now();
                    while settle_start.elapsed() < Duration::from_millis(160) {
                        if !still_valid() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(15));
                    }
                    if !still_valid() || is_ctrl_physically_down() {
                        continue;
                    }
                    let Some(raw) = capture_selected_text(Some(seq)) else {
                        continue;
                    };
                    if !still_valid() {
                        continue;
                    }
                    let word = raw.trim().to_string();
                    if word.len() < 2
                        || word.len() > 28
                        || word.contains(char::is_whitespace)
                        || !word.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'')
                    {
                        continue;
                    }
                    let sug_opt = state_for_reload.try_lock().ok().and_then(|mut g| {
                        let sug = g.dict.suggest_bar(&word, None)?;
                        g.current_word = word.clone();
                        g.active_suggestion = Some(sug.clone());
                        g.selected_idx = 0;
                        g.user_picked_pill = false;
                        g.last_autofix = None;
                        Some(sug)
                    });
                    if let Some(sug) = sug_opt {
                        let (x, y, caret_h) = win_overlay::get_caret_or_cursor_rect();
                        let sseq = SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
                        on_event(
                            HookEvent::Suggest {
                                payload: SuggestPayload {
                                    visible: true,
                                    original: sug.original,
                                    candidates: sug.candidates,
                                    confident: sug.confident,
                                    is_typo: sug.is_typo,
                                    x,
                                    y,
                                    caret_h,
                                },
                                seq: sseq,
                            },
                            None,
                        );
                    }
                }
                HookEvent::FlushLearned(json) => {
                    crate::dict::write_learned_json(&json);
                }
                other => on_event(other, None),
            }
        }
    });

    #[cfg(windows)]
    thread::spawn(run_windows_hook_loop);

    state
}

pub fn set_select_open(open: bool) {
    if let Some(st) = HOOK_STATE.get() {
        if let Ok(mut g) = st.lock() {
            g.select_open = open;
        }
    }
}

pub fn clear_suggestion_state() {
    SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(st) = HOOK_STATE.get() {
        if let Ok(mut g) = st.lock() {
            g.current_word.clear();
            g.active_suggestion = None;
            g.selected_idx = 0;
            g.user_picked_pill = false;
            g.last_autofix = None;
        }
    }
}

pub fn apply_accepted_suggestion(original: String, replacement: String) {
    SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(st) = HOOK_STATE.get() {
        if let Ok(mut g) = st.lock() {
            let prev = g.prev_word.clone();
            let should_flush = g.dict.learn_word(prev.as_deref(), &replacement);
            g.prev_word = Some(replacement.clone());
            if g.line_words.len() >= 24 {
                g.line_words.remove(0);
            }
            g.line_words.push(replacement.clone());
            g.just_spaced = true;
            g.current_word.clear();
            g.active_suggestion = None;
            if should_flush {
                if let Some(json) = g.dict.snapshot_learned_json() {
                    if let Some(tx) = HOOK_TX.get() {
                        let _ = tx.send(HookEvent::FlushLearned(json));
                    }
                }
            }
        }
    }
    if let Some(tx) = HOOK_TX.get() {
        let _ = tx.send(HookEvent::AcceptCurrent {
            original,
            replacement,
        });
    }
}

#[cfg(windows)]
fn run_windows_hook_loop() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, KillTimer, SetTimer, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_TIMER,
    };

    unsafe {
        LAST_HOOK_TICK.store(tick_count(), Ordering::Relaxed);
        let mut kb_hook =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), std::ptr::null_mut(), 0);
        if kb_hook.is_null() {
            return;
        }
        let mut ms_hook =
            SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), std::ptr::null_mut(), 0);
        let timer_id = SetTimer(std::ptr::null_mut(), 0, 2500, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER {
                let mut lii = LASTINPUTINFO {
                    cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                    dwTime: 0,
                };
                if GetLastInputInfo(&mut lii) != 0 {
                    let now = tick_count();
                    let since_input = now.wrapping_sub(lii.dwTime);
                    let since_hook = now.wrapping_sub(LAST_HOOK_TICK.load(Ordering::Relaxed));
                    // User is actively typing/mousing, yet our low-level hooks got nothing for >3.5s:
                    // Windows silently dropped the hook (timeout / sleep / UAC) — self-heal immediately.
                    if since_input < 2_500 && since_hook > 3_500 {
                        if !ms_hook.is_null() {
                            UnhookWindowsHookEx(ms_hook);
                        }
                        if !kb_hook.is_null() {
                            UnhookWindowsHookEx(kb_hook);
                        }
                        kb_hook = SetWindowsHookExW(
                            WH_KEYBOARD_LL,
                            Some(ll_keyboard_proc),
                            std::ptr::null_mut(),
                            0,
                        );
                        ms_hook = SetWindowsHookExW(
                            WH_MOUSE_LL,
                            Some(ll_mouse_proc),
                            std::ptr::null_mut(),
                            0,
                        );
                        LAST_HOOK_TICK.store(now, Ordering::Relaxed);
                    }
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if timer_id != 0 {
            KillTimer(std::ptr::null_mut(), timer_id);
        }
        if !ms_hook.is_null() {
            UnhookWindowsHookEx(ms_hook);
        }
        if !kb_hook.is_null() {
            UnhookWindowsHookEx(kb_hook);
        }
    }
}

/// Auto-dismiss popups when the user clicks outside Neat's overlay (never blocks clicks).
#[cfg(windows)]
unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetWindowRect, IsWindowVisible, MSLLHOOKSTRUCT, WM_LBUTTONDOWN,
        WM_RBUTTONDOWN,
    };

    if code >= 0 {
        LAST_HOOK_TICK.store(tick_count(), Ordering::Relaxed);
    }
    if code >= 0 && (wparam as u32 == WM_LBUTTONDOWN || wparam as u32 == WM_RBUTTONDOWN) {
        if let (Some(state_arc), Some(tx)) = (HOOK_STATE.get(), HOOK_TX.get()) {
            let ms = &*(lparam as *const MSLLHOOKSTRUCT);
            let ph = PILL_HWND.load(Ordering::Relaxed);
            let ch = CARD_HWND.load(Ordering::Relaxed);
            let ah = ASK_HWND.load(Ordering::Relaxed);
            let pt_in_hwnd = |h: isize| -> bool {
                if h == 0 {
                    return false;
                }
                let hw = h as windows_sys::Win32::Foundation::HWND;
                if IsWindowVisible(hw) == 0 {
                    return false;
                }
                let mut rc: RECT = std::mem::zeroed();
                GetWindowRect(hw, &mut rc) != 0
                    && ms.pt.x >= rc.left
                    && ms.pt.x <= rc.right
                    && ms.pt.y >= rc.top
                    && ms.pt.y <= rc.bottom
            };
            let inside_overlay = pt_in_hwnd(ph) || pt_in_hwnd(ch) || pt_in_hwnd(ah);

            if !inside_overlay {
                let click_gen = SELECT_ALL_GEN.fetch_add(1, Ordering::Relaxed) + 1;
                let overlay_vis = crate::native_overlay::is_visible();
                let mut had_any = overlay_vis;
                if let Ok(mut g) = state_arc.try_lock() {
                    had_any = had_any || g.active_suggestion.is_some() || g.select_open;
                    g.current_word.clear();
                    g.line_words.clear();
                    g.just_spaced = false;
                    g.active_suggestion = None;
                    g.selected_idx = 0;
                    g.user_picked_pill = false;
                    g.select_open = false;
                }
                if had_any {
                    SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
                    crate::native_overlay::hide_fast();
                    let _ = tx.send(HookEvent::DismissAll);
                }
                // Detect double-click on a word to surface the suggestion pill (smartphone feel).
                if wparam as u32 == WM_LBUTTONDOWN {
                    thread_local! {
                        static LAST_CLICK: std::cell::Cell<(u32, i32, i32)> =
                            const { std::cell::Cell::new((0, 0, 0)) };
                    }
                    let now = tick_count();
                    let dbl_ms = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime();
                    let (prev_t, prev_x, prev_y) = LAST_CLICK.get();
                    let is_dbl = prev_t != 0
                        && now.wrapping_sub(prev_t) <= dbl_ms
                        && (ms.pt.x - prev_x).abs() <= 4
                        && (ms.pt.y - prev_y).abs() <= 4;
                    if is_dbl {
                        LAST_CLICK.set((0, 0, 0));
                        let _ = tx.send(HookEvent::InspectSelection { seq: click_gen });
                    } else {
                        LAST_CLICK.set((now, ms.pt.x, ms.pt.y));
                    }
                }
            }
        }
    }

    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

#[cfg(windows)]
unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_A, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
        VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
        VK_OEM_1, VK_OEM_7, VK_OEM_COMMA, VK_OEM_PERIOD, VK_Q, VK_RCONTROL, VK_RETURN, VK_RIGHT,
        VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, KBDLLHOOKSTRUCT, LLKHF_INJECTED, WM_KEYDOWN,
        WM_SYSKEYDOWN,
    };

    if code < 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    LAST_HOOK_TICK.store(tick_count(), Ordering::Relaxed);

    let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
    // Ignore our own SendInput keystrokes to prevent feedback loops.
    if (kb.flags & LLKHF_INJECTED) != 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let is_keydown = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
    if !is_keydown {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    let Some(state_arc) = HOOK_STATE.get() else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    let Some(tx) = HOOK_TX.get() else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };

    let vk = kb.vkCode as u16;
    // Never dismiss suggestions or clear word buffer when a modifier key (Alt/Shift/Ctrl) is pressed alone!
    if matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_CAPITAL
    ) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Any real keypress invalidates a pending Ctrl+A popup (so Ctrl+A -> Ctrl+C/V/X never gets hijacked).
    let key_gen = SELECT_ALL_GEN.fetch_add(1, Ordering::Relaxed) + 1;

    let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
    let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
    let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
    let win = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0
        || (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
    let caps = (GetAsyncKeyState(VK_CAPITAL as i32) as u16 & 0x0001) != 0;

    // Ignore blocked apps (Explorer, terminals, password managers, user-paused apps, our own windows).
    // Cached per HWND on the hook thread to avoid OpenProcess/QueryFullProcessImageNameW on every key.
    let fg = GetForegroundWindow();
    let fg_id = fg as isize;
    let blk_ver = BLOCKED_APPS_VER.load(Ordering::Relaxed);
    let (is_blocked, fg_exe) = inspect_foreground_cached(fg, fg_id, blk_ver, state_arc);
    if !fg_exe.is_empty() && !BLOCKED_APPS.contains(&fg_exe.as_str()) {
        let slot = LAST_ACTIVE_EXE.get_or_init(|| Mutex::new(String::new()));
        if let Ok(mut s) = slot.try_lock() {
            if *s != fg_exe {
                *s = fg_exe;
            }
        }
    }
    if is_blocked {
        let own_fg = fg_id == OVERLAY_HWND.load(Ordering::Relaxed)
            || fg_id == CARD_HWND.load(Ordering::Relaxed)
            || fg_id == ASK_HWND.load(Ordering::Relaxed);
        let mut had_any = crate::native_overlay::is_visible() && !own_fg;
        if let Ok(mut g) = state_arc.try_lock() {
            had_any = had_any || g.active_suggestion.is_some() || (g.select_open && !own_fg);
            g.current_word.clear();
            g.line_words.clear();
            g.just_spaced = false;
            g.active_suggestion = None;
            g.last_autofix = None;
            if had_any {
                g.select_open = false;
            }
        }
        if had_any {
            SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::DismissAll);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Reset word buffer and hide stale popup when user switches foreground apps.
    if let Ok(mut g) = state_arc.try_lock() {
        if g.last_fg != 0 && g.last_fg != fg_id {
            let had_any = g.active_suggestion.is_some()
                || g.select_open
                || crate::native_overlay::is_visible();
            g.current_word.clear();
            g.line_words.clear();
            g.prev_word = None;
            g.just_spaced = false;
            g.active_suggestion = None;
            g.select_open = false;
            g.last_autofix = None;
            if had_any {
                SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
                crate::native_overlay::hide_fast();
                let _ = tx.send(HookEvent::DismissAll);
            }
        }
        g.last_fg = fg_id;
    }

    // Esc dismisses either pill or Ctrl+A popup.
    if vk == VK_ESCAPE {
        let mut had_any = crate::native_overlay::is_visible();
        if let Ok(mut g) = state_arc.try_lock() {
            had_any = had_any || g.active_suggestion.is_some() || g.select_open;
            g.current_word.clear();
            g.active_suggestion = None;
            g.select_open = false;
        }
        if had_any {
            SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::DismissAll);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Ctrl+A triggers selection popup on all text (if enabled in Settings; never auto-replaces!).
    let (ctrl_a_on, ai_hk) = state_arc
        .try_lock()
        .ok()
        .map(|g| (g.config.ctrl_a_popup, g.config.ai_hotkey.clone()))
        .unwrap_or((true, "alt+q".into()));
    if ctrl_a_on && vk == VK_A && ctrl && !shift && !alt && !win {
        if let Ok(mut g) = state_arc.lock() {
            g.current_word.clear();
            g.active_suggestion = None;
            g.last_autofix = None;
        }
        let _ = tx.send(HookEvent::SelectAll {
            hwnd: fg as isize,
            x: 0,
            y: 0,
            caret_h: 20,
            release_alt: false,
            allow_compose: false,
            seq: key_gen,
        });
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Configurable AI selection hotkey (default Alt+Q) for selection rewrite OR cursor-ready Ask AI compose.
    let ai_hk_hit = match ai_hk.as_str() {
        "alt+q" => vk == VK_Q && alt && !ctrl && !shift && !win,
        "alt+a" => vk == VK_A && alt && !ctrl && !shift && !win,
        "ctrl+shift+a" => vk == VK_A && ctrl && shift && !alt && !win,
        "ctrl+space" => vk == VK_SPACE && ctrl && !shift && !alt && !win,
        "none" => false,
        _ => vk == VK_Q && alt && !ctrl && !shift && !win,
    };
    if ai_hk_hit {
        if let Ok(mut g) = state_arc.lock() {
            g.current_word.clear();
            g.active_suggestion = None;
            g.last_autofix = None;
        }
        let _ = tx.send(HookEvent::SelectAll {
            hwnd: fg as isize,
            x: 0,
            y: 0,
            caret_h: 20,
            release_alt: alt,
            allow_compose: true,
            seq: key_gen,
        });
        return 1; // swallow AI hotkey
    }

    // Alt+1 / Alt+2 / Alt+3 directly picks candidate #1/#2/#3 while suggestions are visible.
    if alt && !ctrl && !shift && !win && matches!(vk, 0x31..=0x33) {
        let idx = (vk - 0x31) as usize;
        if let Ok(mut g) = state_arc.lock() {
            if g.active_suggestion
                .as_ref()
                .is_some_and(|s| idx < s.candidates.len())
            {
                let sug = g.active_suggestion.take().unwrap();
                let picked = sug.candidates[idx].clone();
                let prev = g.prev_word.clone();
                let should_flush = g.dict.learn_word(prev.as_deref(), &picked);
                g.prev_word = Some(picked.clone());
                g.line_words.push(picked.clone());
                g.just_spaced = true;
                g.current_word.clear();
                g.last_autofix = None;
                if should_flush {
                    if let Some(json) = g.dict.snapshot_learned_json() {
                        let _ = tx.send(HookEvent::FlushLearned(json));
                    }
                }
                let _ = tx.send(HookEvent::AcceptCurrent {
                    original: sug.original,
                    replacement: picked,
                });
                return 1; // swallow Alt+digit
            }
        }
    }

    // Ctrl+Backspace deletes the current (or previous) word; keep line_words in sync so
    // backspacing further still surfaces pills for earlier words.
    if vk == VK_BACK && ctrl && !alt && !shift && !win {
        let mut had_any = crate::native_overlay::is_visible();
        if let Ok(mut g) = state_arc.try_lock() {
            if !g.current_word.is_empty() {
                g.current_word.clear();
                g.just_spaced = !g.line_words.is_empty();
            } else if !g.line_words.is_empty() {
                g.line_words.pop();
                g.prev_word = g.line_words.last().cloned();
                g.just_spaced = !g.line_words.is_empty();
            }
            g.last_autofix = None;
            let had_sug = g.active_suggestion.take().is_some();
            let had_sel = g.select_open;
            g.select_open = false;
            had_any = had_any || had_sug || had_sel;
        }
        if had_any {
            SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::DismissAll);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Any other Ctrl/Alt/Win chord (e.g. Ctrl+C, Ctrl+V, Ctrl+X, Ctrl+Z) clears word buffer and dismisses popups.
    if ctrl || alt || win {
        let mut had_any = crate::native_overlay::is_visible();
        if let Ok(mut g) = state_arc.try_lock() {
            g.current_word.clear();
            let had_sug = g.active_suggestion.take().is_some();
            let had_sel = g.select_open;
            g.select_open = false;
            had_any = had_any || had_sug || had_sel;
        }
        if had_any {
            SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::DismissAll);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Tab accepts the currently highlighted live suggestion ONLY while suggestions are visible.
    if vk == VK_TAB && !shift {
        if let Ok(mut g) = state_arc.lock() {
            if let Some(sug) = g.active_suggestion.take() {
                let idx = g.selected_idx.min(sug.candidates.len().saturating_sub(1));
                g.selected_idx = 0;
                if let Some(picked) = sug.candidates.get(idx).cloned() {
                    let prev = g.prev_word.clone();
                    let should_flush = g.dict.learn_word(prev.as_deref(), &picked);
                    g.prev_word = Some(picked.clone());
                    g.line_words.push(picked.clone());
                    g.just_spaced = true;
                    g.current_word.clear();
                    g.last_autofix = None;
                    if should_flush {
                        if let Some(json) = g.dict.snapshot_learned_json() {
                            let _ = tx.send(HookEvent::FlushLearned(json));
                        }
                    }
                    let _ = tx.send(HookEvent::AcceptCurrent {
                        original: sug.original,
                        replacement: picked,
                    });
                    return 1; // swallow Tab
                }
            }
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Backspace: revert immediate Auto-Fix, step back into previous word across a space, OR pop one letter.
    if vk == VK_BACK {
        if let Ok(mut g) = state_arc.lock() {
            if let Some((orig, repl, delim)) = g.last_autofix.take() {
                if delim == ' ' {
                    if let Some(last) = g.line_words.last_mut() {
                        if *last == repl {
                            *last = orig.clone();
                        }
                    }
                    g.prev_word = Some(orig.clone());
                    g.just_spaced = true;
                }
                g.current_word.clear();
                g.active_suggestion = None;
                let _ = tx.send(HookEvent::RevertAutoFix {
                    original: orig,
                    replacement: repl,
                    delim,
                });
                return 1; // swallow Backspace since Revert re-emits original + delim
            }
            if g.select_open {
                g.select_open = false;
                let _ = tx.send(HookEvent::DismissAll);
            }
            if !g.current_word.is_empty() {
                g.current_word.pop();
                if g.current_word.is_empty() && !g.line_words.is_empty() {
                    g.just_spaced = true;
                }
            } else if g.just_spaced {
                // Deleting the trailing space puts caret right back at the end of the previous word.
                g.just_spaced = false;
                if let Some(prev) = g.line_words.pop() {
                    g.current_word = prev;
                    g.prev_word = g.line_words.last().cloned();
                }
            }
            update_suggestion_locked(&mut g, tx);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Right / Left arrows cycle through suggestion candidates ONLY while a multi-word pill is open.
    if matches!(vk, VK_RIGHT | VK_LEFT) {
        if let Ok(mut g) = state_arc.lock() {
            if let Some(ref sug) = g.active_suggestion {
                let len = sug.candidates.len().min(3);
                if len > 1 {
                    g.selected_idx = if vk == VK_RIGHT {
                        (g.selected_idx + 1) % len
                    } else {
                        (g.selected_idx + len - 1) % len
                    };
                    g.user_picked_pill = true;
                    let _ = tx.send(HookEvent::SelectIndex(g.selected_idx));
                    return 1; // swallow arrow key while picking a suggestion
                }
            }
        }
    }

    // Navigation keys clear word buffer and hide suggestion pill.
    if matches!(
        vk,
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_DELETE
    ) {
        if let Ok(mut g) = state_arc.lock() {
            g.current_word.clear();
            g.line_words.clear();
            g.just_spaced = false;
            g.last_autofix = None;
            if g.active_suggestion.take().is_some() {
                let _ = tx.send(HookEvent::HideSuggest);
            }
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // Check leading ';' snippet trigger (e.g. ";ty", ";sig") before treating ';' as punctuation.
    if vk == VK_OEM_1 && !shift {
        if let Ok(mut g) = state_arc.lock() {
            if g.current_word.is_empty() {
                g.current_word.push(';');
                g.last_autofix = None;
                g.just_spaced = false;
                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
            }
        }
    }

    // Check delimiters (Space, Enter, basic punctuation).
    let delim = match vk {
        VK_SPACE => Some(' '),
        VK_RETURN => Some('\r'),
        VK_OEM_COMMA if !shift => Some(','),
        VK_OEM_PERIOD if !shift => Some('.'),
        VK_OEM_1 if shift => Some(':'),
        VK_OEM_1 if !shift => Some(';'),
        _ => None,
    };

    if let Some(d) = delim {
        if let Ok(mut g) = state_arc.lock() {
            if g.select_open {
                g.select_open = false;
                let _ = tx.send(HookEvent::DismissAll);
            }
            SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let auto_fix = g.config.auto_fix;
            let prev_for_lookup = g.prev_word.clone();
            let sug_opt = g.active_suggestion.take().or_else(|| {
                if auto_fix && word_is_nonempty(&g.current_word) {
                    if let Some(ref prev) = prev_for_lookup {
                        if let Some(gram) = g.dict.check_phrase_grammar(prev, &g.current_word) {
                            return Some(gram);
                        }
                    }
                    g.dict.suggest(&g.current_word, prev_for_lookup.as_deref())
                } else {
                    None
                }
            });
            let picked_from_pill = std::mem::take(&mut g.user_picked_pill);
            let picked_idx = std::mem::take(&mut g.selected_idx);
            let word = std::mem::take(&mut g.current_word);
            let phrase_matches = |sug: &Suggestion| -> bool {
                sug.original == word
                    || prev_for_lookup
                        .as_deref()
                        .is_some_and(|p| sug.original == format!("{p} {word}"))
            };
            // If the user explicitly moved selection in the pill with Left/Right, Space accepts it!
            if d == ' ' && picked_from_pill {
                if let Some(ref sug) = sug_opt {
                    if phrase_matches(sug) {
                        let idx = picked_idx.min(sug.candidates.len().saturating_sub(1));
                        if let Some(chosen) = sug.candidates.get(idx).cloned() {
                            let prev = g.prev_word.clone();
                            let should_flush = g.dict.learn_word(prev.as_deref(), &chosen);
                            g.prev_word = Some(chosen.clone());
                            g.line_words.push(chosen.clone());
                            g.just_spaced = true;
                            if should_flush {
                                if let Some(json) = g.dict.snapshot_learned_json() {
                                    let _ = tx.send(HookEvent::FlushLearned(json));
                                }
                            }
                            g.last_autofix = Some((sug.original.clone(), chosen.clone(), ' '));
                            let _ = tx.send(HookEvent::AutoFix {
                                original: sug.original.clone(),
                                replacement: chosen,
                                delim: ' ',
                            });
                            return 1;
                        }
                    }
                }
            }
            let is_snippet_trigger = word.starts_with(';') && word.len() >= 2;
            if auto_fix || is_snippet_trigger {
                if let Some(ref sug) = sug_opt {
                    if sug.confident && phrase_matches(sug) && (!is_snippet_trigger || d == ' ') {
                        if let Some(first) = sug.candidates.first().cloned() {
                            let prev = g.prev_word.clone();
                            let should_flush = g.dict.learn_word(prev.as_deref(), &first);
                            g.prev_word = if d == ' ' { Some(first.clone()) } else { None };
                            if d == ' ' {
                                if sug.original.contains(' ') {
                                    g.line_words.pop();
                                }
                                if g.line_words.len() >= 24 {
                                    g.line_words.remove(0);
                                }
                                g.line_words.push(first.clone());
                                g.just_spaced = true;
                            } else {
                                g.line_words.clear();
                                g.just_spaced = false;
                            }
                            if should_flush {
                                if let Some(json) = g.dict.snapshot_learned_json() {
                                    let _ = tx.send(HookEvent::FlushLearned(json));
                                }
                            }
                            g.last_autofix = Some((sug.original.clone(), first.clone(), d));
                            let _ = tx.send(HookEvent::AutoFix {
                                original: sug.original.clone(),
                                replacement: first,
                                delim: d,
                            });
                            return 1; // swallow delimiter; worker replays it after replacement
                        }
                    }
                }
            }
            // Read & learn per completed word + feed AI sentence learner when unknown words appear.
            // Skip passive learning when the word was already flagged as a confident typo (e.g. "aoa").
            let was_confident_typo = sug_opt.as_ref().is_some_and(|s| s.is_typo && s.confident);
            if !word.is_empty() {
                let prev = g.prev_word.clone();
                let is_known = g.dict.is_known_word(&word);
                if !was_confident_typo && g.dict.learn_word(prev.as_deref(), &word) {
                    if let Some(json) = g.dict.snapshot_learned_json() {
                        let _ = tx.send(HookEvent::FlushLearned(json));
                    }
                }
                g.recent_words.push(word.clone());
                if !is_known
                    && word.len() >= 3
                    && !g.unknown_words.iter().any(|u| u.eq_ignore_ascii_case(&word))
                    && g.unknown_words.len() < 6
                {
                    g.unknown_words.push(word.clone());
                }
                g.prev_word = if d == ' ' { Some(word.clone()) } else { None };
                if d == ' ' {
                    if g.line_words.len() >= 24 {
                        g.line_words.remove(0);
                    }
                    g.line_words.push(word);
                    g.just_spaced = true;
                } else {
                    g.line_words.clear();
                    g.just_spaced = false;
                }
            } else {
                g.prev_word = None;
                g.just_spaced = false;
                if d != ' ' {
                    g.line_words.clear();
                }
            }

            let sentence_ended = matches!(d, '.' | '\r') || g.recent_words.len() >= 14;
            if sentence_ended {
                if g.config.ai_learn
                    && !g.config.gemini_api_key.trim().is_empty()
                    && !g.unknown_words.is_empty()
                    && g.last_ai_learn.elapsed() >= Duration::from_secs(25)
                {
                    let sentence = g.recent_words.join(" ");
                    let unknowns = std::mem::take(&mut g.unknown_words);
                    g.last_ai_learn = Instant::now();
                    let _ = tx.send(HookEvent::AiLearn { sentence, unknowns });
                } else {
                    g.unknown_words.clear();
                }
                g.recent_words.clear();
            }

            g.last_autofix = None;
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::HideSuggest);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }

    // ASCII letters (A-Z) and apostrophe.
    let ch = if (0x41..=0x5A).contains(&vk) {
        let upper = shift ^ caps;
        let b = if upper { vk as u8 } else { (vk + 32) as u8 };
        Some(b as char)
    } else if vk == VK_OEM_7 && !shift {
        Some('\'')
    } else {
        None
    };

    if let Some(c) = ch {
        if let Ok(mut g) = state_arc.lock() {
            g.last_autofix = None;
            g.just_spaced = false;
            if g.select_open {
                g.select_open = false;
                let _ = tx.send(HookEvent::DismissAll);
            }
            if g.current_word.len() < 28 {
                g.current_word.push(c);
            } else {
                g.current_word.clear();
            }
            update_suggestion_locked(&mut g, tx);
        }
    } else {
        // Digits or symbols break the word.
        if let Ok(mut g) = state_arc.lock() {
            g.current_word.clear();
            g.last_autofix = None;
            if g.active_suggestion.take().is_some() {
                let _ = tx.send(HookEvent::HideSuggest);
            }
        }
    }

    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

#[cfg(windows)]
fn word_is_nonempty(s: &str) -> bool {
    !s.trim().is_empty()
}

#[cfg(windows)]
fn update_suggestion_locked(g: &mut SharedHookState, tx: &Sender<HookEvent>) {
    let seq = SUGGEST_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let hide_now = |g: &mut SharedHookState| {
        if g.active_suggestion.take().is_some() || crate::native_overlay::is_visible() {
            crate::native_overlay::hide_fast();
            let _ = tx.send(HookEvent::HideSuggest);
        }
    };
    if !g.config.live_suggest {
        hide_now(g);
        return;
    }

    if g.current_word.is_empty() {
        hide_now(g);
        return;
    }

    let prev = g.prev_word.as_deref();
    let grammar_hit = prev.and_then(|p| g.dict.check_phrase_grammar(p, &g.current_word));
    let min_len = 2;
    let next_sug = grammar_hit.or_else(|| {
        if g.current_word.len() < min_len {
            None
        } else {
            g.dict.suggest_bar(&g.current_word, prev)
        }
    });
    match next_sug {
        Some(sug) => {
            g.active_suggestion = Some(sug.clone());
            g.selected_idx = 0;
            g.user_picked_pill = false;
            let _ = tx.send(HookEvent::Suggest {
                payload: SuggestPayload {
                    visible: true,
                    original: sug.original,
                    candidates: sug.candidates,
                    confident: sug.confident,
                    is_typo: sug.is_typo,
                    x: 0,
                    y: 0,
                    caret_h: 20,
                },
                seq,
            });
        }
        None => {
            hide_now(g);
        }
    }
}

const NON_GAME_FULLSCREEN_APPS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "code.exe",
    "cursor.exe",
    "notepad.exe",
    "notepad++.exe",
    "whatsapp.exe",
    "telegram.exe",
    "discord.exe",
    "slack.exe",
    "ms-teams.exe",
    "teams.exe",
    "winword.exe",
    "excel.exe",
    "powerpnt.exe",
    "antigravity.exe",
];

#[cfg(windows)]
fn is_fullscreen_game(hwnd: windows_sys::Win32::Foundation::HWND, exe: &str) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, GWL_STYLE, WS_CAPTION};

    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(pquns: *mut i32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongW(hwnd: windows_sys::Win32::Foundation::HWND, nindex: i32) -> i32;
    }

    if hwnd.is_null() {
        return false;
    }
    // QUNS_BUSY = 2, QUNS_RUNNING_D3D_FULL_SCREEN = 3
    let mut state: i32 = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } == 0 && (state == 2 || state == 3) {
        return true;
    }
    if NON_GAME_FULLSCREEN_APPS.contains(&exe) {
        return false;
    }
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CAPTION) != 0 {
            return false;
        }
        let mut rc: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rc) == 0 {
            return false;
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return false;
        }
        rc.left <= mi.rcMonitor.left + 1
            && rc.top <= mi.rcMonitor.top + 1
            && rc.right >= mi.rcMonitor.right - 1
            && rc.bottom >= mi.rcMonitor.bottom - 1
    }
}

#[cfg(windows)]
fn inspect_foreground_cached(
    hwnd: windows_sys::Win32::Foundation::HWND,
    fg_id: isize,
    blk_ver: u64,
    state_arc: &Arc<Mutex<SharedHookState>>,
) -> (bool, String) {
    thread_local! {
        // (fg_id, blk_ver, checked_tick, blocked, exe)
        static FG_CACHE: std::cell::RefCell<(isize, u64, u32, bool, String)> =
            const { std::cell::RefCell::new((0, 0, 0, false, String::new())) };
    }
    let now = tick_count();
    if let Some(hit) = FG_CACHE.with(|c| {
        let b = c.borrow();
        if b.0 == fg_id && b.1 == blk_ver && fg_id != 0 && now.wrapping_sub(b.2) < 1_500 {
            Some((b.3, b.4.clone()))
        } else {
            None
        }
    }) {
        return hit;
    }
    let (own_pid, user_blocked) = state_arc
        .try_lock()
        .ok()
        .map(|g| (g.own_pid, g.blocked_apps_lower.clone()))
        .unwrap_or((0, Vec::new()));
    let (mut blocked, exe) = inspect_foreground_app(hwnd, own_pid, &user_blocked);
    if !blocked && is_fullscreen_game(hwnd, &exe) {
        blocked = true;
    }
    FG_CACHE.with(|c| {
        *c.borrow_mut() = (fg_id, blk_ver, now, blocked, exe.clone());
    });
    (blocked, exe)
}

#[cfg(windows)]
fn inspect_foreground_app(
    hwnd: windows_sys::Win32::Foundation::HWND,
    own_pid: u32,
    user_blocked: &[String],
) -> (bool, String) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    if hwnd.is_null() {
        return (true, String::new());
    }
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == own_pid {
            return (true, String::new());
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return (false, String::new());
        }
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 || len == 0 {
            return (false, String::new());
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = full
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let blocked =
            BLOCKED_APPS.contains(&exe.as_str()) || user_blocked.iter().any(|b| b == &exe);
        (blocked, exe)
    }
}

#[cfg(windows)]
pub fn replace_typed_word(backspaces: usize, replacement: &str, trailing: Option<char>) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VK_BACK, VK_LMENU, VK_MENU, VK_RETURN, VK_RMENU,
    };

    let mut inputs: Vec<INPUT> = Vec::with_capacity((backspaces + replacement.len() + 6) * 2);

    // Release Alt if user triggered via Alt+1/2/3 so VK_BACK never turns into Alt+Backspace (Undo).
    unsafe {
        for vk in [VK_LMENU, VK_RMENU, VK_MENU] {
            if (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
    }

    let push_vk = |list: &mut Vec<INPUT>, vk: u16| {
        list.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        list.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    };

    let push_utf16 = |list: &mut Vec<INPUT>, code: u16| {
        list.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: code,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        list.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: code,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    };

    for _ in 0..backspaces {
        push_vk(&mut inputs, VK_BACK);
    }
    for u in replacement.encode_utf16() {
        push_utf16(&mut inputs, u);
    }
    if let Some(ch) = trailing {
        if ch == '\r' || ch == '\n' {
            push_vk(&mut inputs, VK_RETURN);
        } else {
            for u in ch.encode_utf16(&mut [0u16; 2]) {
                push_utf16(&mut inputs, *u);
            }
        }
    }

    if !inputs.is_empty() {
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

#[cfg(windows)]
fn release_alt_keys() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VK_LMENU, VK_MENU, VK_RMENU,
    };
    let mut ups = Vec::new();
    unsafe {
        for vk in [VK_LMENU, VK_RMENU, VK_MENU] {
            if (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 {
                ups.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
        if !ups.is_empty() {
            SendInput(
                ups.len() as u32,
                ups.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

#[cfg(windows)]
fn send_ctrl_key(vk: u16) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    };
    let make = |k: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: k,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let seq = [
        make(VK_CONTROL, false),
        make(vk, false),
        make(vk, true),
        make(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(
            seq.len() as u32,
            seq.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

#[cfg(windows)]
fn is_ctrl_physically_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LCONTROL, VK_RCONTROL,
    };
    unsafe {
        (GetAsyncKeyState(VK_LCONTROL as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RCONTROL as i32) as u16 & 0x8000) != 0
    }
}

#[cfg(windows)]
fn open_clipboard_retry() -> bool {
    use windows_sys::Win32::System::DataExchange::OpenClipboard;
    for attempt in 0..3 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return true;
        }
        if attempt < 2 {
            thread::sleep(Duration::from_millis(10));
        }
    }
    false
}

#[cfg(windows)]
fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    if !open_clipboard_retry() {
        return None;
    }
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT);
        let result = if !h.is_null() {
            let ptr = GlobalLock(h) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let s = String::from_utf16_lossy(slice);
                GlobalUnlock(h);
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

#[cfg(windows)]
fn write_clipboard_text(text: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;

    if !open_clipboard_retry() {
        return false;
    }
    unsafe {
        EmptyClipboard();
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = utf16.len() * 2;
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
        GlobalUnlock(hmem);
        SetClipboardData(CF_UNICODETEXT, hmem);
        CloseClipboard();
        true
    }
}

#[cfg(windows)]
fn capture_selected_text(abort_seq: Option<u64>) -> Option<String> {
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_C;

    let still_valid = || {
        abort_seq.is_none_or(|seq| SELECT_ALL_GEN.load(Ordering::Relaxed) == seq)
    };
    if !still_valid() || is_ctrl_physically_down() {
        return None;
    }

    let prev = read_clipboard_text();
    let seq_before = unsafe { GetClipboardSequenceNumber() };

    if !still_valid() || is_ctrl_physically_down() {
        return None;
    }
    send_ctrl_key(VK_C);

    let mut seq_after = seq_before;
    for _ in 0..8 {
        thread::sleep(Duration::from_millis(15));
        let cur = unsafe { GetClipboardSequenceNumber() };
        if cur != seq_before {
            seq_after = cur;
            break;
        }
        if !still_valid() {
            return None;
        }
    }
    if seq_after == seq_before {
        return None;
    }

    let captured = read_clipboard_text();
    // Only restore previous clipboard if the user didn't start a new copy/keystroke in the meantime.
    if let Some(old) = prev {
        if still_valid() && unsafe { GetClipboardSequenceNumber() } == seq_after {
            let _ = write_clipboard_text(&old);
        }
    }
    captured
}

#[cfg(windows)]
pub fn replace_selection_with_text(target_hwnd: isize, text: &str) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_V;
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

    let prev = read_clipboard_text();
    if target_hwnd != 0 {
        unsafe {
            SetForegroundWindow(target_hwnd as windows_sys::Win32::Foundation::HWND);
        }
    }
    if write_clipboard_text(text) {
        thread::sleep(Duration::from_millis(55));
        send_ctrl_key(VK_V);
        thread::sleep(Duration::from_millis(110));
        if let Some(old) = prev {
            let _ = write_clipboard_text(&old);
        }
    }
}

#[cfg(windows)]
pub fn undo_in_target(target_hwnd: isize) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_Z;
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

    if target_hwnd != 0 {
        unsafe {
            SetForegroundWindow(target_hwnd as windows_sys::Win32::Foundation::HWND);
        }
    }
    thread::sleep(Duration::from_millis(45));
    send_ctrl_key(VK_Z);
}

#[cfg(not(windows))]
pub fn replace_typed_word(_backspaces: usize, _replacement: &str, _trailing: Option<char>) {}
#[cfg(not(windows))]
pub fn replace_selection_with_text(_target_hwnd: isize, _text: &str) {}
#[cfg(not(windows))]
pub fn undo_in_target(_target_hwnd: isize) {}
