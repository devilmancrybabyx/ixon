//! Administrator privilege detection, AppCompatFlags elevation, and relaunch.

use std::path::Path;

use anyhow::{Context, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};

use crate::config::{DEFAULT_EXE_NAME, DEFAULT_INSTALL_DIR};
use crate::shell::set_context_menu_shield;

pub const APP_COMPAT_KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";

/// Returns `true` if the current process has elevated administrator privileges.
#[must_use]
pub fn is_admin() -> bool {
    // SAFETY: IsUserAnAdmin takes no pointers and has no preconditions.
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Returns the preferred installed executable path when available, otherwise current exe.
#[must_use]
pub fn target_exe_path() -> std::path::PathBuf {
    let installed = Path::new(DEFAULT_INSTALL_DIR).join(DEFAULT_EXE_NAME);
    if installed.exists() {
        return installed;
    }
    std::env::current_exe().unwrap_or(installed)
}

/// Checks if `~ RUNASADMIN` is configured in either HKLM or HKCU AppCompatFlags.
#[must_use]
pub fn is_full_permission_enabled(exe_path: &Path) -> bool {
    let exe_str = exe_path.to_string_lossy();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let hive = RegKey::predef(root);
        if let Ok(key) = hive.open_subkey_with_flags(APP_COMPAT_KEY, KEY_READ)
            && let Ok(val) = key.get_value::<String, _>(exe_str.as_ref())
            && val.to_ascii_uppercase().contains("RUNASADMIN")
        {
            return true;
        }
    }
    false
}

/// Enables or disables automatic Administrator elevation (`~ RUNASADMIN`) for `exe_path`.
/// When running elevated, writes to HKLM (system-wide) as well as HKCU.
pub fn set_full_permission(exe_path: &Path, enabled: bool) -> Result<()> {
    let exe_str = exe_path.to_string_lossy();
    let targets: &[winreg::HKEY] = if is_admin() {
        &[HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
    } else {
        &[HKEY_CURRENT_USER]
    };

    for &root in targets {
        let hive = RegKey::predef(root);
        if enabled {
            let (key, _) = hive
                .create_subkey(APP_COMPAT_KEY)
                .context("failed to open AppCompatFlags registry key")?;
            key.set_value(exe_str.as_ref(), &"~ RUNASADMIN")
                .context("failed to write RUNASADMIN flag")?;
        } else if let Ok(key) = hive.open_subkey_with_flags(APP_COMPAT_KEY, KEY_SET_VALUE) {
            let _ = key.delete_value(exe_str.as_ref());
        }
    }

    let _ = set_context_menu_shield(enabled);
    Ok(())
}

/// Relaunches the given executable with UAC elevation (`runas`). Returns `true` if started.
pub fn relaunch_as_admin(exe_path: &Path, args: &str) -> Result<bool> {
    let exe_w: Vec<u16> = exe_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let args_w: Vec<u16> = args.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Both wide string slices are NUL-terminated and live across the call.
    let res = unsafe {
        ShellExecuteW(
            Some(HWND::default()),
            w!("runas"),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(args_w.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    Ok((res.0 as isize) > 32)
}
