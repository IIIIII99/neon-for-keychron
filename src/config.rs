use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub low_battery_threshold: u8,
    pub critical_battery_threshold: u8,
    pub notify_low_battery: bool,
    pub notify_charging_change: bool,
    pub neon_island_bus_enabled: bool,
    pub neon_island_pipe: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            low_battery_threshold: 20,
            critical_battery_threshold: 10,
            notify_low_battery: true,
            notify_charging_change: true,
            neon_island_bus_enabled: false,
            neon_island_pipe: r"\\.\pipe\neon-island".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CachedState {
    pub percent: Option<u8>,
    pub voltage_mv: Option<u16>,
    pub charging: bool,
    pub transport: String,
    pub last_update: String,
    pub rgb_enabled: Option<bool>,
    pub rgb_brightness: Option<u8>,
    pub rgb_mode: Option<u8>,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("neon-for-keychron");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn state_path() -> PathBuf {
    data_dir().join("state.json")
}

pub fn load_settings() -> Settings {
    let path = settings_path();
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Settings>(&text).unwrap_or_default(),
        Err(_) => {
            let defaults = Settings::default();
            let _ = save_settings(&defaults);
            defaults
        }
    }
}

pub fn save_settings(settings: &Settings) -> std::io::Result<()> {
    let path = settings_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(settings).unwrap_or_default();
    fs::write(&tmp, json)?;
    let _ = fs::remove_file(&path);
    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn load_cached_state() -> Option<CachedState> {
    let text = fs::read_to_string(state_path()).ok()?;
    serde_json::from_str::<CachedState>(&text).ok()
}

pub fn save_cached_state(st: &CachedState) {
    let path = state_path();
    let tmp = path.with_extension("json.tmp");
    if let Ok(json) = serde_json::to_string_pretty(st) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::remove_file(&path);
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "NeonForKeychron";

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let val_name = to_wide(RUN_VALUE);
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            None,
            None,
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enabled: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let val_name = to_wide(RUN_VALUE);
        let ok = if enabled {
            let exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.to_str().map(|s| format!("\"{}\"", s)))
                .unwrap_or_default();
            if exe.is_empty() {
                false
            } else {
                let wide = to_wide(&exe);
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * 2,
                );
                RegSetValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    0,
                    REG_SZ,
                    Some(bytes),
                )
                .is_ok()
            }
        } else {
            RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())).is_ok()
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}
