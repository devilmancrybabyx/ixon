#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod effects;
mod icons;
mod theme;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use ixon_core::config::{AppConfig, clean_cli_path};
use ixon_core::{applicator, permissions, shell};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/app_icon.png");

enum LaunchMode {
    Main { target: Option<PathBuf>, open_settings: bool, minimized: bool },
    Quick { target: PathBuf },
    ElevatedApply { target: PathBuf, ico: Option<PathBuf> },
    Install,
    Uninstall,
}

fn parse_args() -> LaunchMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut target: Option<PathBuf> = None;
    let mut quick = false;
    let mut open_settings = false;
    let mut minimized = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--elevated-apply" if i + 2 < args.len() => {
                let t = clean_cli_path(&args[i + 1]).unwrap_or_default();
                let ico = if args[i + 2].is_empty() {
                    None
                } else {
                    clean_cli_path(&args[i + 2])
                };
                return LaunchMode::ElevatedApply { target: t, ico };
            }
            "--install" => return LaunchMode::Install,
            "--uninstall" => return LaunchMode::Uninstall,
            "--quick" | "-q" => {
                quick = true;
                if i + 1 < args.len() {
                    target = clean_cli_path(&args[i + 1]);
                    i += 1;
                }
            }
            "--target" | "-t" => {
                if i + 1 < args.len() {
                    target = clean_cli_path(&args[i + 1]);
                    i += 1;
                }
            }
            "--settings" | "-s" => open_settings = true,
            "--minimized" => minimized = true,
            other if !other.starts_with('-') && target.is_none() => {
                target = clean_cli_path(other);
            }
            _ => {}
        }
        i += 1;
    }

    if quick && let Some(t) = target {
        return LaunchMode::Quick { target: t };
    }
    LaunchMode::Main {
        target,
        open_settings,
        minimized,
    }
}

fn set_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::w;
    // SAFETY: static NUL-terminated UTF-16 literal.
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("devilmancrybabyx.ixon")) };
}

fn acquire_single_tray_mutex() -> bool {
    use windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;
    // SAFETY: static mutex name; handle intentionally kept alive for process lifetime.
    let handle = unsafe { CreateMutexW(None, true, w!("Local\\ixon_tray_daemon")) };
    if handle.is_err() {
        return true;
    }
    // SAFETY: checks last Win32 error immediately after CreateMutexW.
    let err = unsafe { windows::Win32::Foundation::GetLastError() };
    err != ERROR_ALREADY_EXISTS
}

fn load_app_icon() -> (egui::IconData, Vec<u8>, u32, u32) {
    let img = image::load_from_memory(APP_ICON_PNG)
        .map(|i| i.into_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::from_pixel(32, 32, image::Rgba([124, 92, 252, 255])));
    let (w, h) = img.dimensions();
    let rgba = img.into_raw();
    let icon_data = egui::IconData {
        rgba: rgba.clone(),
        width: w,
        height: h,
    };
    (icon_data, rgba, w, h)
}

fn main() -> Result<()> {
    set_app_user_model_id();
    let mode = parse_args();

    match mode {
        LaunchMode::ElevatedApply { target, ico } => {
            let res = match ico {
                Some(ref ico_p) if !ico_p.as_os_str().is_empty() => {
                    applicator::apply_icon(&target, ico_p).map(|_| ())
                }
                _ => applicator::restore_default(&target),
            };
            std::process::exit(i32::from(res.is_err()));
        }
        LaunchMode::Install => {
            let cfg = AppConfig::load();
            let exe = permissions::target_exe_path();
            let sys = permissions::is_admin();
            shell::install(&exe, &cfg.context_menu_label, cfg.run_as_admin, sys)?;
            return Ok(());
        }
        LaunchMode::Uninstall => {
            shell::uninstall()?;
            return Ok(());
        }
        LaunchMode::Quick { target } => {
            let (icon_data, rgba, iw, ih) = load_app_icon();
            let options = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default()
                    .with_title("ixon")
                    .with_inner_size([700.0, 550.0])
                    .with_min_inner_size([520.0, 400.0])
                    .with_decorations(false)
                    .with_transparent(true)
                    .with_resizable(true)
                    .with_taskbar(true)
                    .with_icon(Arc::new(icon_data)),
                centered: true,
                ..Default::default()
            };
            eframe::run_native(
                "ixon",
                options,
                Box::new(move |cc| {
                    Ok(Box::new(app::IxonApp::new_quick(
                        cc, target, rgba, iw, ih,
                    )))
                }),
            )
            .map_err(|e| anyhow::anyhow!("failed to launch ixon: {e}"))?;
        }
        LaunchMode::Main {
            target,
            open_settings,
            minimized,
        } => {
            if minimized && !acquire_single_tray_mutex() {
                return Ok(());
            }
            let cfg = AppConfig::load();
            if cfg.run_as_admin && !minimized && !permissions::is_admin() {
                let exe = std::env::current_exe().unwrap_or_else(|_| permissions::target_exe_path());
                let pass_args = if open_settings { "--settings" } else { "" };
                if permissions::relaunch_as_admin(&exe, pass_args).unwrap_or(false) {
                    return Ok(());
                }
            }
            let (icon_data, rgba, iw, ih) = load_app_icon();
            let options = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default()
                    .with_title("ixon")
                    .with_inner_size([800.0, 600.0])
                    .with_min_inner_size([540.0, 420.0])
                    .with_decorations(false)
                    .with_transparent(true)
                    .with_resizable(true)
                    .with_visible(!minimized)
                    .with_taskbar(true)
                    .with_icon(Arc::new(icon_data)),
                centered: true,
                ..Default::default()
            };
            eframe::run_native(
                "ixon",
                options,
                Box::new(move |cc| {
                    Ok(Box::new(app::IxonApp::new_main(
                        cc,
                        target,
                        open_settings,
                        minimized,
                        rgba,
                        iw,
                        ih,
                    )))
                }),
            )
            .map_err(|e| anyhow::anyhow!("failed to launch ixon: {e}"))?;
        }
    }
    Ok(())
}
