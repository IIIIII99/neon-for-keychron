use crate::config::Settings;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_IO_PENDING, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const PIPE_PREFIX: &str = r"\\.\pipe\";

/// Validates that a configured pipe path is strictly a local Windows named pipe
/// (`\\.\pipe\<name>`) with no path traversal (`..`), slashes, or extra separators.
pub fn is_valid_pipe_path(path: &str) -> bool {
    let Some(name) = path.strip_prefix(PIPE_PREFIX) else {
        return false;
    };
    if name.is_empty() || name.len() > 128 || name == "." || name == ".." {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Optional non-blocking local IPC emitter (JSON Lines over a Windows named pipe).
/// Completely silent / no-op when disabled in settings (default) or when no listener is running.
pub fn emit_neon_bus_battery(
    settings: &Settings,
    percent: u8,
    voltage_mv: Option<u16>,
    charging: bool,
    transport: &str,
) {
    if !settings.neon_island_bus_enabled || !is_valid_pipe_path(&settings.neon_island_pipe) {
        return;
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let envelope = json!({
        "v": 1,
        "src": "neon-for-keychron",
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

    let mut line = envelope.to_string();
    line.push('\n');
    let pipe_path = settings.neon_island_pipe.clone();

    // Perform the named-pipe write off the UI thread with an overlapped 150 ms timeout
    // so a stalled pipe listener can never freeze the tray UI.
    std::thread::spawn(move || {
        let wide: Vec<u16> = pipe_path.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let Ok(handle) = CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_GENERIC_WRITE.0,
                Default::default(),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            ) else {
                return;
            };

            if let Ok(evt) = CreateEventW(None, true, false, None) {
                let mut ov = OVERLAPPED {
                    hEvent: evt,
                    ..Default::default()
                };
                let mut written = 0u32;
                let bytes = line.as_bytes();
                let res = WriteFile(handle, Some(bytes), Some(&mut written), Some(&mut ov));
                if res.is_err() && GetLastError() == ERROR_IO_PENDING {
                    if WaitForSingleObject(evt, 150) == WAIT_OBJECT_0 {
                        let _ = GetOverlappedResult(handle, &ov, &mut written, false);
                    } else {
                        let _ = CancelIo(handle);
                        let _ = GetOverlappedResult(handle, &ov, &mut written, true);
                    }
                }
                let _ = CloseHandle(evt);
            }
            let _ = CloseHandle(handle);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::is_valid_pipe_path;

    #[test]
    fn valid_pipe_paths() {
        assert!(is_valid_pipe_path(r"\\.\pipe\neon-island"));
        assert!(is_valid_pipe_path(r"\\.\pipe\my_pipe.v1"));
    }

    #[test]
    fn rejects_traversal_and_regular_files() {
        assert!(!is_valid_pipe_path(r"\\.\pipe\..\C:\temp\pwn.txt"));
        assert!(!is_valid_pipe_path(r"\\.\pipe\sub\pipe"));
        assert!(!is_valid_pipe_path(r"\\.\pipe\sub/pipe"));
        assert!(!is_valid_pipe_path(r"\\.\pipe\.."));
        assert!(!is_valid_pipe_path(r"\\.\pipe\."));
        assert!(!is_valid_pipe_path(r"\\.\pipe\"));
        assert!(!is_valid_pipe_path(r"C:\temp\file.txt"));
        assert!(!is_valid_pipe_path(r"\\server\pipe\remote"));
    }
}
