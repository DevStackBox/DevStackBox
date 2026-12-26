// Desktop app preferences mirrored from the frontend (minimize-to-tray, etc.).

use serde::{Deserialize, Serialize};

use crate::utils::paths::user_config_dir;

const SETTINGS_FILE: &str = "app-settings.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuitPolicy {
    #[default]
    Ask,
    Stop,
    Keep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub quit_policy: QuitPolicy,
    #[serde(default)]
    pub auto_start_apache: bool,
    #[serde(default)]
    pub auto_start_mysql: bool,
    #[serde(default = "default_stable_channel")]
    pub update_channel: String,
    #[serde(default)]
    pub language: String,
}

fn default_true() -> bool {
    true
}

fn default_stable_channel() -> String {
    "stable".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            minimize_to_tray: true,
            quit_policy: QuitPolicy::Ask,
            auto_start_apache: false,
            auto_start_mysql: false,
            language: "en".into(),
            update_channel: default_stable_channel(),
        }
    }
}

#[test]
fn existing_profiles_ask_before_stopping_services() {
    let old: AppSettings = serde_json::from_str(r#"{"minimizeToTray":false}"#).unwrap();
    assert_eq!(old.quit_policy, QuitPolicy::Ask);
    for policy in [QuitPolicy::Ask, QuitPolicy::Keep, QuitPolicy::Stop] {
        let settings = AppSettings {
            quit_policy: policy,
            ..old.clone()
        };
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<AppSettings>(&saved)
                .unwrap()
                .quit_policy,
            policy
        );
    }
    assert!(serde_json::from_str::<AppSettings>(r#"{"quitPolicy":"force"}"#).is_err());
}

fn settings_path() -> std::path::PathBuf {
    user_config_dir().join(SETTINGS_FILE)
}

pub fn read_app_settings() -> AppSettings {
    let path = settings_path();
    if !path.exists() {
        return AppSettings::default();
    }
    match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

static SETTINGS_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

// The quit dialog and Settings both use the native preference. A frontend
// startup sync must never reset a remembered choice.
pub fn write_app_settings(settings: &AppSettings) -> Result<(), String> {
    let _lock = SETTINGS_WRITE.lock().map_err(|_| "Settings unavailable")?;
    let mut next = settings.clone();
    next.quit_policy = read_app_settings().quit_policy;
    save(&next)
}

#[tauri::command]
pub fn set_quit_policy(policy: QuitPolicy) -> Result<(), String> {
    let _lock = SETTINGS_WRITE.lock().map_err(|_| "Settings unavailable")?;
    let mut next = read_app_settings();
    next.quit_policy = policy;
    save(&next)
}

fn save(settings: &AppSettings) -> Result<(), String> {
    let path = settings_path();
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize app settings: {}", e))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write app settings: {}", e))
}
