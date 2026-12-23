//! Native Windows Shell icon application for folders, shortcuts (`.lnk`), and files.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    FCS_FORCEWRITE, FCSM_ICONFILE, IShellLinkW, SEE_MASK_NOCLOSEPROCESS, SHChangeNotify,
    SHCNE_ASSOCCHANGED, SHCNE_ATTRIBUTES, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_FLUSH,
    SHCNF_IDLIST, SHCNF_PATHW, SHELLEXECUTEINFOW, SHFOLDERCUSTOMSETTINGS,
    SHGetSetFolderCustomSettings, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COMMAND,
    WM_SETTINGCHANGE,
};
use windows::core::{Interface, PCWSTR, PWSTR, w};

use crate::history::strip_verbatim;

const EXPLORER_REFRESH_CMD: usize = 41504;

/// Detects the target type and applies `ico_path`, returning a user-friendly status message.
pub fn apply_icon(target_path: &Path, ico_path: &Path) -> Result<String> {
    if !target_path.exists() {
        return Err(anyhow!("target path does not exist: {}", target_path.display()));
    }
    if !ico_path.exists() {
        return Err(anyhow!("icon file not found: {}", ico_path.display()));
    }

    let name = target_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    if target_path.is_dir() {
        apply_to_folder(target_path, ico_path)?;
        Ok(format!("Applied icon to folder {name}"))
    } else if is_lnk(target_path) {
        apply_to_shortcut(target_path, ico_path)?;
        Ok(format!("Applied icon to shortcut {name}"))
    } else {
        let lnk = create_shortcut_for_file(target_path, ico_path)?;
        let lnk_name = lnk
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(format!("Created shortcut {lnk_name}"))
    }
}

/// Restores the default Windows icon for a folder or `.lnk` shortcut.
pub fn restore_default(target_path: &Path) -> Result<()> {
    if target_path.is_dir() {
        restore_folder_icon(target_path)
    } else if is_lnk(target_path) {
        restore_shortcut_icon(target_path)
    } else {
        Ok(())
    }
}

/// Applies an icon to a Windows folder via `SHGetSetFolderCustomSettings` + UTF-16LE `desktop.ini`.
pub fn apply_to_folder(folder: &Path, ico: &Path) -> Result<()> {
    let folder_clean = strip_verbatim(&folder.to_string_lossy());
    let ico_clean = strip_verbatim(&ico.to_string_lossy());
    let ini_path = folder.join("desktop.ini");

    let write_res = (|| -> Result<()> {
        let mut ico_w = to_wide(&ico_clean);
        let folder_w = to_wide(&folder_clean);
        let mut fcs = SHFOLDERCUSTOMSETTINGS {
            dwSize: u32::try_from(std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>()).unwrap_or(0),
            dwMask: FCSM_ICONFILE,
            pszIconFile: PWSTR(ico_w.as_mut_ptr()),
            iIconIndex: 0,
            ..Default::default()
        };
        // SAFETY: fcs and folder_w remain alive and NUL-terminated throughout the call.
        unsafe {
            let _ = SHGetSetFolderCustomSettings(&mut fcs, PCWSTR(folder_w.as_ptr()), FCS_FORCEWRITE);
        }

        if ini_path.exists() {
            set_attrs(&ini_path, FILE_ATTRIBUTE_NORMAL.0);
        }
        let content = format!(
            "[.ShellClassInfo]\r\nIconResource={ico_clean},0\r\nIconFile={ico_clean}\r\nIconIndex=0\r\n[ViewState]\r\nMode=\r\nVid=\r\nFolderType=Generic\r\n"
        );
        let mut raw = Vec::with_capacity(2 + content.len() * 2);
        raw.extend_from_slice(&[0xFF, 0xFE]); // UTF-16LE BOM
        for unit in content.encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&ini_path, raw)
            .with_context(|| format!("failed to write {}", ini_path.display()))?;

        set_attrs(&ini_path, FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0);

        let cur_attrs = get_attrs(folder);
        if cur_attrs != INVALID_FILE_ATTRIBUTES {
            // Toggle READONLY so Explorer immediately re-evaluates desktop.ini.
            set_attrs(folder, cur_attrs & !FILE_ATTRIBUTE_READONLY.0);
            set_attrs(folder, cur_attrs | FILE_ATTRIBUTE_READONLY.0);
        } else {
            set_attrs(folder, FILE_ATTRIBUTE_READONLY.0);
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        if apply_with_elevation(&folder_clean, &ico_clean)? {
            notify_shell(Some(folder));
            return Ok(());
        }
        return Err(err);
    }

    notify_shell(Some(folder));
    Ok(())
}

/// Restores default folder icon by removing `desktop.ini` and clearing `READONLY`.
pub fn restore_folder_icon(folder: &Path) -> Result<()> {
    let ini_path = folder.join("desktop.ini");
    let folder_clean = strip_verbatim(&folder.to_string_lossy());
    let res = (|| -> Result<()> {
        if ini_path.exists() {
            set_attrs(&ini_path, FILE_ATTRIBUTE_NORMAL.0);
            fs::remove_file(&ini_path)
                .with_context(|| format!("failed to remove {}", ini_path.display()))?;
        }
        let attrs = get_attrs(folder);
        if attrs != INVALID_FILE_ATTRIBUTES {
            set_attrs(folder, attrs & !FILE_ATTRIBUTE_READONLY.0);
        }
        Ok(())
    })();
    if let Err(err) = res {
        if apply_with_elevation(&folder_clean, "")? {
            notify_shell(Some(folder));
            return Ok(());
        }
        return Err(err);
    }
    notify_shell(Some(folder));
    Ok(())
}

/// Applies an icon to a `.lnk` shortcut directly via COM `IShellLinkW` + `IPersistFile`.
pub fn apply_to_shortcut(lnk: &Path, ico: &Path) -> Result<()> {
    let lnk_clean = strip_verbatim(&lnk.to_string_lossy());
    let ico_clean = strip_verbatim(&ico.to_string_lossy());
    let res = with_com(|| {
        // SAFETY: COM is initialized on the current thread by with_com.
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let persist: IPersistFile = link.cast()?;
        let lnk_w = to_wide(&lnk_clean);
        let ico_w = to_wide(&ico_clean);
        // SAFETY: wide buffers are NUL-terminated and live across the COM calls.
        unsafe {
            persist.Load(PCWSTR(lnk_w.as_ptr()), windows::Win32::System::Com::STGM(2))?; // STGM_READWRITE
            link.SetIconLocation(PCWSTR(ico_w.as_ptr()), 0)?;
            persist.Save(PCWSTR(lnk_w.as_ptr()), true)?;
        }
        Ok(())
    });

    if let Err(err) = res {
        if apply_with_elevation(&lnk_clean, &ico_clean)? {
            notify_shell(Some(lnk));
            return Ok(());
        }
        return Err(err);
    }

    notify_shell(Some(lnk));
    Ok(())
}

/// Restores default icon on a `.lnk` shortcut by pointing `IconLocation` back to its target.
pub fn restore_shortcut_icon(lnk: &Path) -> Result<()> {
    let lnk_clean = strip_verbatim(&lnk.to_string_lossy());
    let res = with_com(|| {
        // SAFETY: COM is initialized on the current thread by with_com.
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let persist: IPersistFile = link.cast()?;
        let lnk_w = to_wide(&lnk_clean);
        let mut target_buf = vec![0u16; 1024];
        // SAFETY: buffers are valid and NUL-terminated.
        unsafe {
            persist.Load(PCWSTR(lnk_w.as_ptr()), windows::Win32::System::Com::STGM(2))?;
            let _ = link.GetPath(&mut target_buf, std::ptr::null_mut(), 0);
            link.SetIconLocation(PCWSTR(target_buf.as_ptr()), 0)?;
            persist.Save(PCWSTR(lnk_w.as_ptr()), true)?;
        }
        Ok(())
    });
    if let Err(err) = res {
        if apply_with_elevation(&lnk_clean, "")? {
            notify_shell(Some(lnk));
            return Ok(());
        }
        return Err(err);
    }
    notify_shell(Some(lnk));
    Ok(())
}

/// Creates a `.lnk` shortcut pointing to `file` with custom icon `ico`.
pub fn create_shortcut_for_file(file: &Path, ico: &Path) -> Result<std::path::PathBuf> {
    let parent = file.parent().context("file has no parent directory")?;
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "shortcut".to_owned());
    let lnk_path = parent.join(format!("{stem}.lnk"));
    let file_clean = strip_verbatim(&file.to_string_lossy());
    let parent_clean = strip_verbatim(&parent.to_string_lossy());
    let ico_clean = strip_verbatim(&ico.to_string_lossy());
    let lnk_clean = strip_verbatim(&lnk_path.to_string_lossy());

    create_shortcut(&lnk_clean, &file_clean, "", &parent_clean, &ico_clean)?;
    notify_shell(Some(&lnk_path));
    Ok(lnk_path)
}

/// General-purpose shortcut creator reused by both the app and the installer.
pub fn create_shortcut(
    lnk_path: &str,
    target_path: &str,
    arguments: &str,
    working_dir: &str,
    icon_path: &str,
) -> Result<()> {
    with_com(|| {
        // SAFETY: COM is initialized on the current thread by with_com.
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let persist: IPersistFile = link.cast()?;
        let target_w = to_wide(target_path);
        let args_w = to_wide(arguments);
        let dir_w = to_wide(working_dir);
        let icon_w = to_wide(icon_path);
        let lnk_w = to_wide(lnk_path);
        // SAFETY: all wide strings are NUL-terminated and live through Save().
        unsafe {
            link.SetPath(PCWSTR(target_w.as_ptr()))?;
            if !arguments.is_empty() {
                link.SetArguments(PCWSTR(args_w.as_ptr()))?;
            }
            if !working_dir.is_empty() {
                link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))?;
            }
            if !icon_path.is_empty() {
                link.SetIconLocation(PCWSTR(icon_w.as_ptr()), 0)?;
            }
            persist.Save(PCWSTR(lnk_w.as_ptr()), true)?;
        }
        Ok(())
    })
}

/// Broadcasts synchronous Shell change notifications and forces Explorer/Desktop redraw.
pub fn notify_shell(target_path: Option<&Path>) {
    // SAFETY: SHChangeNotify is safe with valid NUL-terminated UTF-16 paths or null pointers.
    unsafe {
        let flush_path = SHCNF_PATHW | SHCNF_FLUSH;
        if let Some(p) = target_path
            && p.exists()
        {
            let clean = strip_verbatim(&p.to_string_lossy());
            let w = to_wide(&clean);
            let ptr = w.as_ptr().cast();
            SHChangeNotify(SHCNE_UPDATEITEM, flush_path, Some(ptr), None);
            SHChangeNotify(SHCNE_ATTRIBUTES, flush_path, Some(ptr), None);
            if p.is_dir() {
                SHChangeNotify(SHCNE_UPDATEDIR, flush_path, Some(ptr), None);
                if let Some(parent) = p.parent() {
                    let pc = strip_verbatim(&parent.to_string_lossy());
                    let pw = to_wide(&pc);
                    SHChangeNotify(SHCNE_UPDATEDIR, flush_path, Some(pw.as_ptr().cast()), None);
                }
            }
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST | SHCNF_FLUSH, None, None);
        let env_w = to_wide("Environment");
        let _ = SendMessageTimeoutW(
            HWND(0xffff_usize as _), // HWND_BROADCAST
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(env_w.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
        let _ = EnumWindows(Some(enum_explorer_refresh), LPARAM(0));
    }
}

unsafe extern "system" fn enum_explorer_refresh(hwnd: HWND, _: LPARAM) -> BOOL {
    let mut class_buf = [0u16; 64];
    // SAFETY: class_buf has valid writable storage for GetClassNameW.
    let len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if len > 0 {
        let name = String::from_utf16_lossy(&class_buf[..len as usize]);
        if matches!(
            name.as_str(),
            "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW"
        ) {
            // SAFETY: posting standard refresh WM_COMMAND to Explorer window.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(EXPLORER_REFRESH_CMD), LPARAM(0)) };
        }
    }
    BOOL(1)
}

fn apply_with_elevation(target: &str, ico: &str) -> Result<bool> {
    let exe = std::env::current_exe().context("failed to locate current exe")?;
    let exe_w = to_wide(&strip_verbatim(&exe.to_string_lossy()));
    let params = format!("--elevated-apply \"{target}\" \"{ico}\"");
    let params_w = to_wide(&params);

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(std::mem::size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };

    // SAFETY: sei and its wide string pointers remain valid across ShellExecuteExW.
    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok.is_err() || sei.hProcess.is_invalid() {
        return Ok(false);
    }
    // SAFETY: valid process handle returned because SEE_MASK_NOCLOSEPROCESS was set.
    let wait = unsafe { WaitForSingleObject(sei.hProcess, 30_000) };
    let mut exit_code = 1u32;
    // SAFETY: querying exit code and closing the process handle owned by this function.
    unsafe {
        let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
        let _ = CloseHandle(sei.hProcess);
    }
    Ok(wait.0 == 0 && exit_code == 0)
}

fn with_com<F: FnOnce() -> Result<()>>(f: F) -> Result<()> {
    // SAFETY: balances CoInitializeEx with CoUninitialize on this thread.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let need_uninit = hr.is_ok();
    let res = f();
    if need_uninit {
        // SAFETY: matches successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    res
}

fn is_lnk(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_attrs(path: &Path) -> u32 {
    let w = to_wide(&strip_verbatim(&path.to_string_lossy()));
    // SAFETY: w is NUL-terminated.
    unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) }
}

fn set_attrs(path: &Path, attrs: u32) {
    let w = to_wide(&strip_verbatim(&path.to_string_lossy()));
    // SAFETY: w is NUL-terminated.
    unsafe {
        let _ = SetFileAttributesW(
            PCWSTR(w.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(attrs),
        );
    }
}
