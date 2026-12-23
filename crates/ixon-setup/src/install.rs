//! File installation, registry setup, shortcuts, and uninstaller routines.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use ixon_core::config::{AppConfig, DEFAULT_EXE_NAME};
use ixon_core::{applicator, autostart, permissions, shell};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ixon";

pub const EMBEDDED_IXON_EXE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/embedded_ixon.bin"));

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub install_dir: PathBuf,
    pub context_menu: bool,
    pub full_admin: bool,
    pub start_with_windows: bool,
    pub create_shortcuts: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: PathBuf::from(ixon_core::config::DEFAULT_INSTALL_DIR),
            context_menu: true,
            full_admin: true,
            start_with_windows: true,
            create_shortcuts: true,
        }
    }
}

/// Performs full system installation to `opts.install_dir` (default `C:\Program Files\ixon`).
pub fn perform_install(opts: &InstallOptions, report: impl Fn(&str, f32)) -> Result<PathBuf> {
    if EMBEDDED_IXON_EXE.is_empty() {
        return Err(anyhow!(
            "installer payload is empty; rebuild ixon-setup after building ixon.exe"
        ));
    }

    report("Preparing installation directory...", 0.15);
    fs::create_dir_all(&opts.install_dir)
        .with_context(|| format!("failed to create {}", opts.install_dir.display()))?;

    // Stop any running ixon instance so exe replacement succeeds cleanly.
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", DEFAULT_EXE_NAME])
        .output();

    let exe_path = opts.install_dir.join(DEFAULT_EXE_NAME);
    report("Installing ixon.exe to C: drive...", 0.35);
    fs::write(&exe_path, EMBEDDED_IXON_EXE)
        .with_context(|| format!("failed to write {}", exe_path.display()))?;

    // Copy installer itself as uninstall.exe for Windows Add/Remove Programs.
    let uninstall_exe = opts.install_dir.join("uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe()
        && !self_exe.eq(&uninstall_exe)
    {
        let _ = fs::copy(&self_exe, &uninstall_exe);
    }

    // Save initial config matching installer choices.
    let mut cfg = AppConfig::load();
    cfg.run_as_admin = opts.full_admin;
    cfg.start_with_windows = opts.start_with_windows;
    let _ = cfg.save();

    if opts.context_menu {
        report("Registering Explorer context menu...", 0.58);
        shell::install(
            &exe_path,
            &cfg.context_menu_label,
            opts.full_admin,
            permissions::is_admin(),
        )?;
    }

    if opts.full_admin {
        report("Configuring full Administrator permissions...", 0.72);
        permissions::set_full_permission(&exe_path, true)?;
    }

    if opts.start_with_windows {
        report("Enabling startup with Windows...", 0.82);
        let _ = autostart::set_enabled(true, &exe_path);
    }

    if opts.create_shortcuts {
        report("Creating Start Menu and Desktop shortcuts...", 0.90);
        let exe_s = exe_path.to_string_lossy();
        let dir_s = opts.install_dir.to_string_lossy();
        if let Some(programs) = start_menu_programs_dir() {
            let _ = fs::create_dir_all(&programs);
            let lnk = programs.join("ixon.lnk");
            let _ = applicator::create_shortcut(&lnk.to_string_lossy(), &exe_s, "", &dir_s, &exe_s);
        }
        if let Some(desktop) = public_desktop_dir() {
            let lnk = desktop.join("ixon.lnk");
            let _ = applicator::create_shortcut(&lnk.to_string_lossy(), &exe_s, "", &dir_s, &exe_s);
        }
    }

    report("Registering uninstaller...", 0.96);
    register_uninstaller(&opts.install_dir, &exe_path, &uninstall_exe);
    applicator::notify_shell(None);
    report("Installation complete.", 1.0);
    Ok(exe_path)
}

/// Removes context menu entries, startup key, shortcuts, Add/Remove Programs entry, and install folder.
pub fn perform_uninstall() -> Result<()> {
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", DEFAULT_EXE_NAME])
        .output();

    let install_dir = PathBuf::from(ixon_core::config::DEFAULT_INSTALL_DIR);
    let exe_path = install_dir.join(DEFAULT_EXE_NAME);
    let _ = shell::uninstall();
    let _ = permissions::set_full_permission(&exe_path, false);
    let _ = autostart::set_enabled(false, &exe_path);

    if let Some(programs) = start_menu_programs_dir() {
        let _ = fs::remove_file(programs.join("ixon.lnk"));
    }
    if let Some(desktop) = public_desktop_dir() {
        let _ = fs::remove_file(desktop.join("ixon.lnk"));
    }

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let _ = hklm.delete_subkey_all(UNINSTALL_KEY);
    let _ = fs::remove_file(&exe_path);
    applicator::notify_shell(None);
    Ok(())
}

fn register_uninstaller(install_dir: &Path, exe_path: &Path, uninstall_exe: &Path) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok((key, _)) = hklm.create_subkey(UNINSTALL_KEY) else {
        return;
    };
    let _ = key.set_value("DisplayName", &"ixon");
    let _ = key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"));
    let _ = key.set_value("Publisher", &"devilmancrybabyx");
    let _ = key.set_value("DisplayIcon", &format!("{},0", exe_path.display()));
    let _ = key.set_value("InstallLocation", &install_dir.to_string_lossy().as_ref());
    let _ = key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstall_exe.display()),
    );
    let _ = key.set_value("NoModify", &1u32);
    let _ = key.set_value("NoRepair", &1u32);
}

fn start_menu_programs_dir() -> Option<PathBuf> {
    std::env::var_os("ProgramData")
        .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"))
}

fn public_desktop_dir() -> Option<PathBuf> {
    std::env::var_os("PUBLIC").map(|p| PathBuf::from(p).join("Desktop"))
}
