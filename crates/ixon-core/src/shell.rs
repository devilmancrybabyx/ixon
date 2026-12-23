//! Windows Explorer context menu registration (`HKLM` and `HKCU`).

use std::path::Path;

use anyhow::{Context, Result};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};

pub const REG_KEY_BASES: [&str; 4] = [
    r"Directory\shell\ChangeIcon",
    r"Directory\Background\shell\ChangeIcon",
    r"lnkfile\shell\ChangeIcon",
    r"*\shell\ChangeIcon",
];

/// Returns `true` if the context menu entry exists in either HKLM (system-wide) or HKCU.
#[must_use]
pub fn is_installed() -> bool {
    let subkey = format!(r"Software\Classes\{}", REG_KEY_BASES[0]);
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let hive = RegKey::predef(root);
        if hive.open_subkey_with_flags(&subkey, KEY_READ).is_ok() {
            return true;
        }
    }
    false
}

/// Installs Explorer context menu entries pointing to `exe_path`.
/// Uses `HKLM` when `system_wide` is true (installer/admin), otherwise `HKCU`.
pub fn install(
    exe_path: &Path,
    menu_label: &str,
    with_admin_shield: bool,
    system_wide: bool,
) -> Result<()> {
    let root = if system_wide {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    };
    let hive = RegKey::predef(root);
    let exe_str = exe_path.to_string_lossy();
    let item_cmd = format!("\"{exe_str}\" --quick \"%1\"");
    let bg_cmd = format!("\"{exe_str}\" --quick \"%V\"");
    let icon_val = format!("{exe_str},0");

    for base in REG_KEY_BASES {
        let full = format!(r"Software\Classes\{base}");
        let (key, _) = hive
            .create_subkey(&full)
            .with_context(|| format!("failed to create registry key {full}"))?;
        let label = if base.contains("Background") {
            "Change Folder Icon"
        } else {
            menu_label
        };
        key.set_value("", &label)
            .context("failed to write context menu label")?;
        key.set_value("Icon", &icon_val)
            .context("failed to write context menu icon")?;
        if with_admin_shield {
            key.set_value("HasLUAShield", &"")
                .context("failed to write HasLUAShield")?;
        } else {
            let _ = key.delete_value("HasLUAShield");
        }

        let cmd_path = format!(r"{full}\command");
        let (cmd_key, _) = hive
            .create_subkey(&cmd_path)
            .with_context(|| format!("failed to create registry key {cmd_path}"))?;
        let cmd = if base.contains("Background") {
            &bg_cmd
        } else {
            &item_cmd
        };
        cmd_key
            .set_value("", cmd)
            .context("failed to write context menu command")?;
    }
    Ok(())
}

/// Removes context menu entries from HKCU and (if elevated) HKLM.
pub fn uninstall() -> Result<()> {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let hive = RegKey::predef(root);
        for base in REG_KEY_BASES {
            let full = format!(r"Software\Classes\{base}");
            let _ = hive.delete_subkey_all(&full);
        }
    }
    Ok(())
}

/// Toggles the `HasLUAShield` badge on all existing context menu entries.
pub fn set_context_menu_shield(enabled: bool) -> Result<()> {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let hive = RegKey::predef(root);
        for base in REG_KEY_BASES {
            let full = format!(r"Software\Classes\{base}");
            if let Ok(key) = hive.open_subkey_with_flags(&full, KEY_SET_VALUE) {
                if enabled {
                    let _ = key.set_value("HasLUAShield", &"");
                } else {
                    let _ = key.delete_value("HasLUAShield");
                }
            }
        }
    }
    Ok(())
}
