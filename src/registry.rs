//! User-scope (HKCU, zero UAC/Admin required) Windows Registry integrations:
//! - Windows Explorer / Desktop right-click context menu ("Abrir DockView")
//! - Start with Windows (`Run` key)

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("DockView");

const EXPLORER_BG_SUBKEY: PCWSTR =
    w!("Software\\Classes\\Directory\\Background\\shell\\DockView");
const EXPLORER_BG_CMD_SUBKEY: PCWSTR =
    w!("Software\\Classes\\Directory\\Background\\shell\\DockView\\command");

fn wide_bytes(s: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    let mut bytes = Vec::with_capacity(wide.len() * 2);
    for unit in wide {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn current_exe_quoted() -> Option<(String, String)> {
    let exe = std::env::current_exe().ok()?;
    let raw = exe.to_string_lossy().to_string();
    let quoted = format!("\"{raw}\"");
    Some((raw, quoted))
}

/// Returns `true` if DockView is registered in `HKCU\...\Run`.
pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_QUERY_VALUE, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

/// Enables or disables starting DockView with Windows for the current user.
pub fn set_autostart_enabled(enabled: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .is_err()
        {
            return false;
        }

        let ok = if enabled {
            if let Some((_, quoted)) = current_exe_quoted() {
                let data = wide_bytes(&quoted);
                RegSetValueExW(hkey, RUN_VALUE_NAME, 0, REG_SZ, Some(&data)).is_ok()
            } else {
                false
            }
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VALUE_NAME);
            true
        };

        let _ = RegCloseKey(hkey);
        ok
    }
}

/// Returns `true` if "Abrir DockView" is registered in the Windows Explorer / Desktop background context menu.
pub fn is_explorer_menu_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            EXPLORER_BG_SUBKEY,
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegCloseKey(hkey);
            true
        } else {
            false
        }
    }
}

/// Adds or removes "Abrir DockView" from the Windows Explorer & Desktop background right-click menu (`HKCU`).
pub fn set_explorer_menu_enabled(enabled: bool) -> bool {
    unsafe {
        if !enabled {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, EXPLORER_BG_SUBKEY);
            return true;
        }

        let Some((raw_exe, quoted_exe)) = current_exe_quoted() else {
            return false;
        };

        // 1. Create parent key: ...\shell\DockView
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            EXPLORER_BG_SUBKEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .is_err()
        {
            return false;
        }

        let label = wide_bytes("Abrir DockView");
        let icon = wide_bytes(&format!("{raw_exe},0"));
        let ok1 = RegSetValueExW(hkey, None, 0, REG_SZ, Some(&label)).is_ok();
        let ok2 = RegSetValueExW(hkey, w!("Icon"), 0, REG_SZ, Some(&icon)).is_ok();
        let _ = RegCloseKey(hkey);
        if !(ok1 && ok2) {
            return false;
        }

        // 2. Create command key: ...\shell\DockView\command
        let mut cmd_key = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            EXPLORER_BG_CMD_SUBKEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut cmd_key,
            None,
        )
        .is_err()
        {
            return false;
        }

        let cmd = wide_bytes(&quoted_exe);
        let ok3 = RegSetValueExW(cmd_key, None, 0, REG_SZ, Some(&cmd)).is_ok();
        let _ = RegCloseKey(cmd_key);
        ok3
    }
}
