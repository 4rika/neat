#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod dict;
mod gemini;
mod native_overlay;
mod win_hook;
mod win_overlay;

use config::{load_config, save_config, sync_autostart, AppConfig};
use native_overlay::OverlayAction;
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use win_hook::{HookEvent, SharedHookState};

struct AppState {
    hook: Arc<Mutex<SharedHookState>>,
    live_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    autofix_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
}

fn open_settings_window(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(existing) = app_handle.get_webview_window("settings") {
            let _ = existing.unminimize();
            let _ = existing.show();
            let _ = existing.set_focus();
            return;
        }
        let cfg = app_handle
            .state::<AppState>()
            .hook
            .lock()
            .map(|g| g.config.clone())
            .unwrap_or_default();
        let bg = match cfg.theme.as_str() {
            "dark" => tauri::window::Color(22, 22, 21, 255),
            _ => tauri::window::Color(247, 246, 243, 255),
        };
        let _ = WebviewWindowBuilder::new(
            &app_handle,
            "settings",
            WebviewUrl::App("index.html#settings".into()),
        )
        .title("Neat")
        .inner_size(430.0, 575.0)
        .resizable(false)
        .maximizable(false)
        .background_color(bg)
        .center()
        .build();
    });
}

fn sync_tray_checks(app: &AppHandle, cfg: &AppConfig) {
    let st = app.state::<AppState>();
    if let Ok(g) = st.live_item.lock() {
        if let Some(item) = g.as_ref() {
            let _ = item.set_checked(cfg.live_suggest);
        }
    };
    if let Ok(g) = st.autofix_item.lock() {
        if let Some(item) = g.as_ref() {
            let _ = item.set_checked(cfg.auto_fix);
        }
    };
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LearnedFixDto {
    bad: String,
    good: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LanguagePackDto {
    code: String,
    label: String,
    built_in: bool,
    downloaded: bool,
    enabled: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfoDto {
    current: String,
    latest: String,
    has_update: bool,
    url: String,
}

fn sync_blocked_lower(g: &mut SharedHookState) {
    g.blocked_apps_lower = g
        .config
        .blocked_apps
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
}

#[tauri::command]
fn get_config(state: tauri::State<AppState>) -> AppConfig {
    state
        .hook
        .lock()
        .map(|g| g.config.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn save_app_config(
    app: AppHandle,
    state: tauri::State<AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let mut clean = config;
    if clean.gemini_model.trim().is_empty() {
        clean.gemini_model = config::DEFAULT_GEMINI_MODEL.into();
    }
    if !matches!(clean.theme.as_str(), "auto" | "light" | "dark") {
        clean.theme = "auto".into();
    }
    if !matches!(clean.ai_hotkey.as_str(), "alt+q" | "alt+a" | "ctrl+shift+a" | "ctrl+space" | "none") {
        clean.ai_hotkey = "alt+q".into();
    }
    clean.blocked_apps = clean
        .blocked_apps
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    clean.blocked_apps.sort();
    clean.blocked_apps.dedup();
    if !clean.enabled_langs.iter().any(|l| l == "en") {
        clean.enabled_langs.insert(0, "en".into());
    }
    if !clean.enabled_langs.iter().any(|l| l == "id") {
        clean.enabled_langs.insert(1, "id".into());
    }
    clean.gemini_api_key = clean.gemini_api_key.trim().to_string();
    clean.gemini_model = clean.gemini_model.trim().to_string();

    save_config(&clean)?;
    let _ = sync_autostart(clean.autostart);

    if let Ok(mut g) = state.hook.lock() {
        g.config = clean.clone();
        sync_blocked_lower(&mut g);
    }
    native_overlay::set_theme(&clean.theme);
    sync_tray_checks(&app, &clean);
    let _ = app.emit("config-changed", &clean);
    Ok(clean)
}

#[tauri::command]
fn reset_app_config(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<AppConfig, String> {
    let defaults = AppConfig::default();
    save_config(&defaults)?;
    let _ = sync_autostart(defaults.autostart);
    if let Ok(mut g) = state.hook.lock() {
        g.config = defaults.clone();
        sync_blocked_lower(&mut g);
        g.dict.load_extra_langs(&defaults.enabled_langs);
    }
    native_overlay::set_theme(&defaults.theme);
    sync_tray_checks(&app, &defaults);
    let _ = app.emit("config-changed", &defaults);
    Ok(defaults)
}

#[tauri::command]
async fn test_gemini_key(api_key: String, model: String) -> Result<String, String> {
    gemini::test_key(&api_key, &model).await
}

#[tauri::command]
async fn list_gemini_models(api_key: String) -> Result<Vec<String>, String> {
    gemini::list_models(&api_key).await
}

#[tauri::command]
fn open_custom_dict() -> Result<String, String> {
    let path = dict::ensure_custom_dict_file()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("notepad.exe")
            .arg(&path)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Failed to open Notepad: {e}"))?;
    }
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn reload_custom_dict(state: tauri::State<AppState>) -> Result<usize, String> {
    let _ = dict::ensure_custom_dict_file()?;
    let mut g = state
        .hook
        .lock()
        .map_err(|_| "State unavailable.".to_string())?;
    Ok(g.dict.reload_custom())
}

#[tauri::command]
fn get_learned_count(state: tauri::State<AppState>) -> usize {
    state
        .hook
        .lock()
        .map(|g| g.dict.learned_count())
        .unwrap_or(0)
}

#[tauri::command]
fn clear_learned_dict(state: tauri::State<AppState>) -> Result<(), String> {
    let mut g = state
        .hook
        .lock()
        .map_err(|_| "State unavailable.".to_string())?;
    g.dict.clear_learned();
    Ok(())
}

#[tauri::command]
fn get_learned_fixes(state: tauri::State<AppState>) -> Vec<LearnedFixDto> {
    state
        .hook
        .lock()
        .map(|g| {
            g.dict
                .list_learned_fixes()
                .into_iter()
                .map(|(bad, good)| LearnedFixDto { bad, good })
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
fn remove_learned_fix(state: tauri::State<AppState>, bad: String) -> Result<bool, String> {
    let mut g = state
        .hook
        .lock()
        .map_err(|_| "State unavailable.".to_string())?;
    Ok(g.dict.remove_learned_fix(&bad))
}

#[tauri::command]
fn export_dictionary_backup(state: tauri::State<AppState>) -> Result<String, String> {
    let g = state
        .hook
        .lock()
        .map_err(|_| "State unavailable.".to_string())?;
    g.dict.export_backup_json()
}

#[tauri::command]
fn import_dictionary_backup(
    state: tauri::State<AppState>,
    json: String,
) -> Result<(usize, usize), String> {
    let mut g = state
        .hook
        .lock()
        .map_err(|_| "State unavailable.".to_string())?;
    g.dict.import_backup_json(&json)
}

#[tauri::command]
fn get_language_packs(state: tauri::State<AppState>) -> Vec<LanguagePackDto> {
    let enabled = state
        .hook
        .lock()
        .map(|g| g.config.enabled_langs.clone())
        .unwrap_or_else(|_| vec!["en".into(), "id".into()]);
    let mut out = vec![
        LanguagePackDto { code: "en".into(), label: "English".into(), built_in: true, downloaded: true, enabled: true },
        LanguagePackDto { code: "id".into(), label: "Indonesia".into(), built_in: true, downloaded: true, enabled: true },
    ];
    let dir = dict::dicts_dir();
    for &(code, label) in dict::OPTIONAL_LANGS {
        let downloaded = dir.join(format!("{code}.txt")).exists();
        let is_on = enabled.iter().any(|l| l.eq_ignore_ascii_case(code));
        out.push(LanguagePackDto {
            code: code.into(),
            label: label.into(),
            built_in: false,
            downloaded,
            enabled: is_on,
        });
    }
    out
}

#[tauri::command]
async fn toggle_language_pack(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    code: String,
    enabled: bool,
) -> Result<AppConfig, String> {
    let c = code.trim().to_ascii_lowercase();
    if !dict::OPTIONAL_LANGS.iter().any(|(lc, _)| *lc == c) {
        return Err(format!("Unsupported language pack: {c}"));
    }
    if enabled {
        let dir = dict::dicts_dir();
        let path = dir.join(format!("{c}.txt"));
        if !path.exists() {
            std::fs::create_dir_all(&dir).map_err(|e| format!("Failed creating dicts dir: {e}"))?;
            let url = format!(
                "https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018/{c}/{c}_50k.txt"
            );
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .map_err(|e| format!("HTTP error: {e}"))?;
            let resp = client
                .get(&url)
                .send()
                .await
                .map_err(|e| format!("Download failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Wordlist unavailable ({})", resp.status()));
            }
            let body = resp.text().await.map_err(|e| format!("Read failed: {e}"))?;
            let mut clean_lines = Vec::with_capacity(15_000);
            for line in body.lines() {
                if clean_lines.len() >= 15_000 {
                    break;
                }
                let w = line.split_whitespace().next().unwrap_or("").trim().to_ascii_lowercase();
                if w.len() >= 2 && w.len() <= 26 && w.is_ascii() && w.bytes().all(|b| b.is_ascii_alphabetic()) {
                    clean_lines.push(w);
                }
            }
            if clean_lines.is_empty() {
                return Err("Downloaded wordlist was empty.".into());
            }
            std::fs::write(&path, clean_lines.join("\n"))
                .map_err(|e| format!("Save failed: {e}"))?;
        }
    }

    let next_cfg = {
        let mut g = state
            .hook
            .lock()
            .map_err(|_| "State unavailable.".to_string())?;
        if enabled {
            if !g.config.enabled_langs.iter().any(|l| l == &c) {
                g.config.enabled_langs.push(c);
            }
        } else {
            g.config.enabled_langs.retain(|l| l != &c);
        }
        save_config(&g.config)?;
        let langs = g.config.enabled_langs.clone();
        g.dict.load_extra_langs(&langs);
        g.config.clone()
    };
    let _ = app.emit("config-changed", &next_cfg);
    Ok(next_cfg)
}

fn parse_semver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches('v');
    let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[tauri::command]
async fn check_for_update() -> Result<UpdateInfoDto, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Neat-App")
        .build()
        .map_err(|e| format!("HTTP error: {e}"))?;
    let resp = client
        .get("https://api.github.com/repos/4rika/neat/releases/latest")
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub returned {}", resp.status()));
    }
    let val: serde_json::Value = resp.json().await.map_err(|e| format!("Parse error: {e}"))?;
    let latest_tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current)
        .to_string();
    let url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/4rika/neat/releases/latest")
        .to_string();
    let has_update = parse_semver(&latest_tag) > parse_semver(&current);
    Ok(UpdateInfoDto {
        current,
        latest: latest_tag.trim_start_matches('v').to_string(),
        has_update,
        url,
    })
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://github.com/4rika/neat") {
        return Err("Refused unexpected URL.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .arg(&url)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Failed opening browser: {e}"))?;
    }
    Ok(())
}

#[cfg(windows)]
fn acquire_single_instance_or_wake() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, OpenEventW, SetEvent, EVENT_MODIFY_STATE,
    };
    let name: Vec<u16> = "Local\\NeatAppWakeEvent\0".encode_utf16().collect();
    unsafe {
        let handle = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if !existing.is_null() {
                SetEvent(existing);
                CloseHandle(existing);
            }
            CloseHandle(handle);
            return false;
        }
        if !handle.is_null() {
            let _ = WAKE_HANDLE.set(handle as isize);
        }
    }
    true
}

#[cfg(windows)]
static WAKE_HANDLE: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

#[cfg(windows)]
fn spawn_wake_listener(app: AppHandle) {
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    if let Some(&handle) = WAKE_HANDLE.get() {
        std::thread::spawn(move || loop {
            let res = unsafe {
                WaitForSingleObject(handle as windows_sys::Win32::Foundation::HANDLE, INFINITE)
            };
            if res == 0 {
                open_settings_window(&app);
            } else {
                break;
            }
        });
    }
}

fn main() {
    #[cfg(windows)]
    if !acquire_single_instance_or_wake() {
        return;
    }

    let initial_cfg = load_config();
    let app_handle_slot: Arc<Mutex<Option<AppHandle>>> = Arc::new(Mutex::new(None));
    let slot_for_overlay = app_handle_slot.clone();
    let slot_for_hook = app_handle_slot.clone();

    // Start the zero-WebView2 native Win32 overlay first (~1-2 MB RAM).
    native_overlay::start_overlay(initial_cfg.theme.clone(), move |action| {
        let Some(app) = slot_for_overlay.lock().ok().and_then(|g| g.clone()) else {
            return;
        };
        match action {
            OverlayAction::AcceptSuggest {
                original,
                replacement,
            } => {
                win_hook::apply_accepted_suggestion(original, replacement);
            }
            OverlayAction::AddWord { word } => {
                win_hook::clear_suggestion_state();
                if let Ok(mut g) = app.state::<AppState>().hook.lock() {
                    if let Ok(changed) = g.dict.add_custom_allow(&word) {
                        if changed {
                            if let Some(json) = g.dict.snapshot_learned_json() {
                                std::thread::spawn(move || dict::write_learned_json(&json));
                            }
                        }
                    }
                }
            }
            OverlayAction::RunAi {
                mode,
                text,
                custom_prompt,
            } => {
                let app_clone = app.clone();
                tauri::async_runtime::spawn(async move {
                    let (api_key, model) = {
                        let st = app_clone.state::<AppState>();
                        let Ok(g) = st.hook.lock() else { return };
                        (g.config.gemini_api_key.clone(), g.config.gemini_model.clone())
                    };
                    let res = gemini::transform_text(
                        &api_key,
                        &model,
                        &mode,
                        &text,
                        custom_prompt.as_deref(),
                    )
                    .await
                    .map(|r| (r.text, r.note));
                    native_overlay::set_ai_result(res);
                });
            }
            OverlayAction::ApplyText { hwnd, text } => {
                win_hook::set_select_open(false);
                // Passively learn vocabulary from applied AI outputs.
                if let Ok(mut g) = app.state::<AppState>().hook.lock() {
                    if g.dict.learn_from_text(&text) {
                        if let Some(json) = g.dict.snapshot_learned_json() {
                            std::thread::spawn(move || dict::write_learned_json(&json));
                        }
                    }
                }
                std::thread::spawn(move || {
                    win_hook::replace_selection_with_text(hwnd, &text);
                    std::thread::sleep(std::time::Duration::from_millis(3500));
                    native_overlay::hide();
                });
            }
            OverlayAction::Undo { hwnd } => {
                win_hook::set_select_open(false);
                std::thread::spawn(move || {
                    win_hook::undo_in_target(hwnd);
                });
            }
            OverlayAction::OpenSettings => {
                win_hook::set_select_open(false);
                open_settings_window(&app);
            }
            OverlayAction::Dismiss => {
                win_hook::set_select_open(false);
                win_hook::clear_suggestion_state();
            }
        }
    });

    // Give the overlay thread a moment to create its HWNDs for mouse outside-click hit-testing.
    for _ in 0..20 {
        let oh = native_overlay::overlay_hwnd();
        let ph = native_overlay::pill_hwnd();
        let ch = native_overlay::card_hwnd();
        let ah = native_overlay::ask_hwnd();
        if oh != 0 && ph != 0 && ch != 0 && ah != 0 {
            win_hook::set_overlay_hwnd(oh);
            win_hook::set_pill_hwnd(ph);
            win_hook::set_card_hwnd(ch);
            win_hook::set_ask_hwnd(ah);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let hook_state = win_hook::start_hook(initial_cfg.clone(), move |ev, text_opt| {
        let oh = native_overlay::overlay_hwnd();
        let ph = native_overlay::pill_hwnd();
        let ch = native_overlay::card_hwnd();
        let ah = native_overlay::ask_hwnd();
        if oh != 0 { win_hook::set_overlay_hwnd(oh); }
        if ph != 0 { win_hook::set_pill_hwnd(ph); }
        if ch != 0 { win_hook::set_card_hwnd(ch); }
        if ah != 0 { win_hook::set_ask_hwnd(ah); }
        match ev {
            HookEvent::Suggest { payload, .. } => {
                native_overlay::show_suggest(
                    payload.original,
                    payload.candidates,
                    payload.is_typo,
                    payload.x,
                    payload.y,
                    payload.caret_h,
                );
            }
            HookEvent::SelectIndex(idx) => {
                native_overlay::set_suggest_index(idx);
            }
            HookEvent::HideSuggest
            | HookEvent::DismissAll
            | HookEvent::AcceptCurrent { .. }
            | HookEvent::AutoFix { .. } => {
                native_overlay::hide();
            }
            HookEvent::SelectAll {
                hwnd,
                x,
                y,
                caret_h,
                ..
            } => {
                if let Some(text) = text_opt {
                    native_overlay::show_select(text, hwnd, x, y, caret_h);
                }
            }
            HookEvent::AiLearn { sentence, unknowns } => {
                let Some(app_clone) = slot_for_hook.lock().ok().and_then(|g| g.clone()) else {
                    return;
                };
                tauri::async_runtime::spawn(async move {
                    let (api_key, model) = {
                        let st = app_clone.state::<AppState>();
                        let Ok(g) = st.hook.lock() else { return };
                        (g.config.gemini_api_key.clone(), g.config.gemini_model.clone())
                    };
                    if let Ok((valid, fixes)) =
                        gemini::analyze_words_for_learning(&api_key, &model, &sentence, &unknowns)
                            .await
                    {
                        let st = app_clone.state::<AppState>();
                        if let Ok(mut g) = st.hook.lock() {
                            if g.dict.apply_ai_learning(&valid, &fixes) {
                                if let Some(json) = g.dict.snapshot_learned_json() {
                                    dict::write_learned_json(&json);
                                }
                            }
                        };
                    }
                });
            }
            HookEvent::RevertAutoFix { .. } | HookEvent::FlushLearned(_) => {}
        }
    });

    let app = tauri::Builder::default()
        .manage(AppState {
            hook: hook_state,
            live_item: Mutex::new(None),
            autofix_item: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_app_config,
            reset_app_config,
            test_gemini_key,
            list_gemini_models,
            open_custom_dict,
            reload_custom_dict,
            get_learned_count,
            clear_learned_dict,
            get_learned_fixes,
            remove_learned_fix,
            export_dictionary_backup,
            import_dictionary_backup,
            get_language_packs,
            toggle_language_pack,
            check_for_update,
            open_url
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Ok(mut slot) = app_handle_slot.lock() {
                *slot = Some(handle.clone());
            }

            let cfg = load_config();
            let open_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let live_item = CheckMenuItem::with_id(
                app,
                "live",
                "Live Suggestion",
                true,
                cfg.live_suggest,
                None::<&str>,
            )?;
            let autofix_item = CheckMenuItem::with_id(
                app,
                "autofix",
                "Auto-Fix",
                true,
                cfg.auto_fix,
                None::<&str>,
            )?;
            let pause_app_item = MenuItem::with_id(
                app,
                "pause_app",
                "Pause in Last App",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&open_item, &live_item, &autofix_item, &pause_app_item, &sep, &quit_item],
            )?;

            if let Ok(mut g) = app.state::<AppState>().live_item.lock() {
                *g = Some(live_item);
            }
            if let Ok(mut g) = app.state::<AppState>().autofix_item.lock() {
                *g = Some(autofix_item);
            }

            let icon = app
                .default_window_icon()
                .cloned()
                .expect("default icon missing");

            let _tray = TrayIconBuilder::new()
                .icon(icon)
                .tooltip(concat!("Neat v", env!("CARGO_PKG_VERSION")))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_settings_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "settings" => open_settings_window(app),
                    "live" => {
                        let st = app.state::<AppState>();
                        let next = st.hook.lock().ok().map(|mut g| {
                            g.config.live_suggest = !g.config.live_suggest;
                            let _ = save_config(&g.config);
                            g.config.clone()
                        });
                        if let Some(cfg) = next {
                            sync_tray_checks(app, &cfg);
                            let _ = app.emit("config-changed", &cfg);
                        }
                    }
                    "autofix" => {
                        let st = app.state::<AppState>();
                        let next = st.hook.lock().ok().map(|mut g| {
                            g.config.auto_fix = !g.config.auto_fix;
                            let _ = save_config(&g.config);
                            g.config.clone()
                        });
                        if let Some(cfg) = next {
                            sync_tray_checks(app, &cfg);
                            let _ = app.emit("config-changed", &cfg);
                        }
                    }
                    "pause_app" => {
                        let exe = win_hook::last_active_exe();
                        if !exe.is_empty() {
                            let st = app.state::<AppState>();
                            let next = st.hook.lock().ok().map(|mut g| {
                                if !g.config.blocked_apps.iter().any(|b| b == &exe) {
                                    g.config.blocked_apps.push(exe.clone());
                                    g.config.blocked_apps.sort();
                                    let _ = save_config(&g.config);
                                    sync_blocked_lower(&mut g);
                                }
                                g.config.clone()
                            });
                            if let Some(cfg) = next {
                                native_overlay::hide();
                                let _ = app.emit("config-changed", &cfg);
                            }
                        }
                    }
                    "quit" => {
                        if let Ok(mut g) = app.state::<AppState>().hook.lock() {
                            if let Some(json) = g.dict.snapshot_learned_json() {
                                dict::write_learned_json(&json);
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            #[cfg(windows)]
            spawn_wake_listener(handle.clone());

            // Open Settings on first run when API key is empty.
            if cfg.gemini_api_key.trim().is_empty() {
                open_settings_window(&handle);
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error building Neat");

    app.run(|_, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
