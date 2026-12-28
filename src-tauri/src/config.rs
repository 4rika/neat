use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub theme: String,
    pub live_suggest: bool,
    pub auto_fix: bool,
    pub ai_learn: bool,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub autostart: bool,
    pub blocked_apps: Vec<String>,
    pub ctrl_a_popup: bool,
    pub ai_hotkey: String,
    pub enabled_langs: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            live_suggest: true,
            auto_fix: false,
            ai_learn: true,
            gemini_api_key: String::new(),
            gemini_model: DEFAULT_GEMINI_MODEL.into(),
            autostart: false,
            blocked_apps: Vec::new(),
            ctrl_a_popup: true,
            ai_hotkey: "alt+q".into(),
            enabled_langs: vec!["en".into(), "id".into()],
        }
    }
}

pub fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("Neat").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = serde_json::from_str(&raw).unwrap_or_default();
    if cfg.gemini_model.trim().is_empty() {
        cfg.gemini_model = DEFAULT_GEMINI_MODEL.into();
    }
    if !matches!(cfg.theme.as_str(), "auto" | "light" | "dark") {
        cfg.theme = "auto".into();
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to save config: {e}"))
}

#[cfg(windows)]
pub fn sync_autostart(enabled: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const TASK_NAME: &str = "NeatAppAutostart";

    // Clean legacy Run key if any.
    let _ = Command::new("reg.exe")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "Neat",
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if !enabled {
        let _ = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        return Ok(());
    }

    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate exe: {e}"))?;
    let exe_str = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{exe_str}</Command></Exec>
  </Actions>
</Task>"#
    );

    let tmp = std::env::temp_dir().join("neat_autostart.xml");
    let mut utf16 = Vec::with_capacity(xml.len() * 2 + 2);
    utf16.extend_from_slice(&[0xFF, 0xFE]);
    for u in xml.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    fs::write(&tmp, utf16).map_err(|e| format!("Failed to write task xml: {e}"))?;

    let status = Command::new("schtasks.exe")
        .args(["/Create", "/TN", TASK_NAME, "/XML"])
        .arg(&tmp)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = fs::remove_file(&tmp);

    match status {
        Ok(s) if s.success() => Ok(()),
        _ => {
            // Fallback to HKCU Run if Task Scheduler is blocked by policy.
            let val = format!("\"{}\"", exe.to_string_lossy());
            Command::new("reg.exe")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Neat",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &val,
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Autostart fallback failed: {e}"))?;
            Ok(())
        }
    }
}

#[cfg(not(windows))]
pub fn sync_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}
