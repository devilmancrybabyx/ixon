//! Start-with-Windows toggle using `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use std::path::Path;

use anyhow::{Context, Result};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "ixon";

/// Returns `true` if ixon is currently registered to launch at Windows sign-in.
#[must_use]
pub fn is_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|key| key.get_value::<String, _>(VALUE_NAME))
        .is_ok()
}

/// Enables or disables starting ixon silently in the tray on Windows sign-in.
pub fn set_enabled(enabled: bool, exe_path: &Path) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let (key, _) = hkcu
            .create_subkey(RUN_KEY)
            .context("failed to open Windows Run registry key")?;
        let command = format!("\"{}\" --minimized", exe_path.display());
        key.set_value(VALUE_NAME, &command)
            .context("failed to register startup entry")?;
    } else if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
        let _ = key.delete_value(VALUE_NAME);
    }
    Ok(())
}
