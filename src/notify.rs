use crate::config::Settings;
use serde_json::json;
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// Optional non-blocking local IPC emitter (JSON Lines over a Windows named pipe).
/// Completely silent / no-op when disabled in settings (default) or when no listener is running.
pub fn emit_neon_bus_battery(
    settings: &Settings,
    percent: u8,
    voltage_mv: Option<u16>,
    charging: bool,
    transport: &str,
) {
    if !settings.neon_island_bus_enabled
        || !settings.neon_island_pipe.starts_with(r"\\.\pipe\")
    {
        return;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let envelope = json!({
        "v": 1,
        "src": "neon-keychron",
        "type": "nk.battery",
        "ts": ts,
        "pid": std::process::id(),
        "data": {
            "device": "Keychron K8 Pro",
            "percent": percent,
            "voltage_mv": voltage_mv,
            "charging": charging,
            "transport": transport
        }
    });

    if let Ok(mut f) = OpenOptions::new().write(true).open(&settings.neon_island_pipe) {
        let mut line = envelope.to_string();
        line.push('\n');
        let _ = f.write_all(line.as_bytes());
    }
}
