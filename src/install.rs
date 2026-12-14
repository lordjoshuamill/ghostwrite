//! Installing and uninstalling without a terminal.
//!
//! Double-clicking a downloaded Ghostwrite.exe opens a small install window. Installing
//! copies the exe to %LOCALAPPDATA%\Ghostwrite, adds desktop and Start menu shortcuts,
//! registers it under Settings > Apps so Windows can uninstall it, and starts it.

use crate::system;
use std::path::{Path, PathBuf};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const UNINSTALL_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ghostwrite");
/// Asks a running background copy to quit (used before replacing the exe).
pub const WM_APP_QUIT: u32 = WM_APP + 21;

pub fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Ghostwrite")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("ghostwrite.exe")
}

pub fn is_installed() -> bool {
    installed_exe().exists()
}

/// True when this process is the installed copy (not a download being run).
pub fn running_from_install() -> bool {
    let (Ok(me), Ok(inst)) = (
        std::env::current_exe().and_then(|p| p.canonicalize()),
        installed_exe().canonicalize(),
    ) else {
        return false;
    };
    me == inst
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

pub fn desktop_shortcut() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop).map(|d| d.join("Ghostwrite.lnk"))
}

pub fn start_menu_shortcut() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs).map(|d| d.join("Ghostwrite.lnk"))
}

fn make_shortcut(link: &Path, target: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        sl.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            sl.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        sl.SetDescription(w!("Ghostwrite: AI suggestions as you type"))?;
        sl.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
        let pf: IPersistFile = sl.cast()?;
        pf.Save(&HSTRING::from(link.as_os_str()), true)?;
        Ok(())
    }
}

/// Asks the running background copy to quit and waits for it to go.
pub fn stop_background() {
    if let Some(h) = system::background_window() {
        unsafe {
            let _ = PostMessageW(h, WM_APP_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if !system::background_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    // Give Windows a moment to release the exe file.
    std::thread::sleep(std::time::Duration::from_millis(400));
}

fn set_reg_str(key: HKEY, name: &str, value: &str) {
    let name = HSTRING::from(name);
    let v: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
        let _ = RegSetValueExW(key, &name, 0, REG_SZ, Some(bytes));
    }
}

fn set_reg_dword(key: HKEY, name: &str, value: u32) {
    let name = HSTRING::from(name);
    unsafe {
        let _ = RegSetValueExW(key, &name, 0, REG_DWORD, Some(&value.to_le_bytes()));
    }
}

fn register_uninstall(exe: &Path) {
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .is_err()
        {
            return;
        }
        let exe_s = exe.to_string_lossy().to_string();
        set_reg_str(key, "DisplayName", "Ghostwrite");
        set_reg_str(key, "DisplayVersion", env!("CARGO_PKG_VERSION"));
        set_reg_str(key, "Publisher", "Ghostwrite (prototype)");
        set_reg_str(key, "DisplayIcon", &exe_s);
        set_reg_str(key, "InstallLocation", &install_dir().to_string_lossy());
        set_reg_str(key, "UninstallString", &format!("\"{exe_s}\" --uninstall"));
        set_reg_dword(key, "NoModify", 1);
        set_reg_dword(key, "NoRepair", 1);
        let kb = std::fs::metadata(exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
        set_reg_dword(key, "EstimatedSize", kb);
        let _ = RegCloseKey(key);
    }
}

/// Installs (or updates) Ghostwrite from the running exe. Returns a short error on failure.
pub fn install(desktop_icon: bool, start_with_windows: bool) -> Result<(), String> {
    let src = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    stop_background();

    let dest = installed_exe();
    let mut last_err = String::new();
    let mut copied = false;
    for _ in 0..20 {
        match std::fs::copy(&src, &dest) {
            Ok(_) => {
                copied = true;
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                stop_background();
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
    if !copied {
        return Err(format!(
            "the old Ghostwrite is still open ({last_err}). Quit it from its tray icon and try again"
        ));
    }

    // Shortcuts.
    if let Some(link) = start_menu_shortcut() {
        make_shortcut(&link, &dest).map_err(|e| format!("couldn't add the Start menu entry: {e}"))?;
    }
    if let Some(link) = desktop_shortcut() {
        if desktop_icon {
            make_shortcut(&link, &dest).map_err(|e| format!("couldn't add the desktop icon: {e}"))?;
        } else {
            let _ = std::fs::remove_file(link);
        }
    }

    register_uninstall(&dest);
    system::set_autostart(start_with_windows);

    // Remove what the older terminal setup added.
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let old = PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Ghostwrite.lnk");
        let _ = std::fs::remove_file(old);
    }

    // Start the background app.
    std::process::Command::new(&dest)
        .arg("--background")
        .spawn()
        .map_err(|e| format!("installed, but couldn't start it: {e}"))?;
    Ok(())
}

fn ask(title: &str, text: &str) -> bool {
    let t = HSTRING::from(title);
    let b = HSTRING::from(text);
    unsafe { MessageBoxW(None, &b, &t, MB_YESNO | MB_ICONQUESTION) == IDYES }
}

/// Removes Ghostwrite after asking. Run as `ghostwrite.exe --uninstall` (Settings > Apps uses this).
pub fn uninstall_flow() {
    if !ask(
        "Uninstall Ghostwrite",
        "Remove Ghostwrite from this PC?\n\nYour settings are kept in case you install it again. Ollama and its models are not touched.",
    ) {
        return;
    }
    stop_background();
    for link in [desktop_shortcut(), start_menu_shortcut()].into_iter().flatten() {
        let _ = std::fs::remove_file(link);
    }
    system::set_autostart(false);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL_KEY);
    }
    // This exe may be the installed one, which can't delete itself while running:
    // let a hidden command remove the folder a moment after we exit.
    // Only ever remove our own folder, and only when its location is certain.
    let dir = install_dir();
    let safe = std::env::var_os("LOCALAPPDATA").is_some()
        && dir.is_absolute()
        && dir.file_name().map(|n| n == "Ghostwrite").unwrap_or(false);
    if safe {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/C ping 127.0.0.1 -n 3 > nul & rmdir /s /q \"{}\"", dir.display()))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    system::info_box("Ghostwrite", "Ghostwrite has been removed.");
}
