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

/// Process ids of other running Ghostwrite copies whose exe is one of `paths`.
fn copies_running_from(paths: &[PathBuf]) -> Vec<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let targets: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
    let me = std::process::id();
    let mut found = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
            if e.th32ProcessID != me && name == "ghostwrite.exe" {
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                    let mut buf = [0u16; 1024];
                    let mut n = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n).is_ok() {
                        let path = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
                        if targets.contains(&path) {
                            found.push(e.th32ProcessID);
                        }
                    }
                    let _ = CloseHandle(h);
                }
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    found
}

fn terminate(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let ok = TerminateProcess(h, 0).is_ok();
        if ok {
            let _ = WaitForSingleObject(h, 3000);
        }
        let _ = CloseHandle(h);
        ok
    }
}

/// Ends every other process running from the installed exe, such as an open
/// app window, so the file can be replaced. Returns how many were ended.
fn stop_installed_copies() -> usize {
    copies_running_from(&[installed_exe()]).into_iter().filter(|&pid| terminate(pid)).count()
}

/// Closes every other Ghostwrite (app windows and background copies, from this
/// exe or the installed one): asks their windows to close, then ends any that
/// are still running after two seconds. Used by Quit in the tray.
pub fn close_other_copies() {
    let mut paths = vec![installed_exe()];
    if let Ok(me) = std::env::current_exe() {
        paths.push(me);
    }
    let pids = copies_running_from(&paths);
    if pids.is_empty() {
        return;
    }
    unsafe extern "system" fn close_if_owned(hwnd: windows::Win32::Foundation::HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
        let pids = &*(lparam.0 as *const Vec<u32>);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pids.contains(&pid) {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        true.into()
    }
    unsafe {
        let _ = EnumWindows(Some(close_if_owned), LPARAM(&pids as *const Vec<u32> as isize));
    }
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if copies_running_from(&paths).is_empty() {
            return;
        }
    }
    for pid in copies_running_from(&paths) {
        terminate(pid);
    }
}

/// Where a running exe is moved so the new one can take its place.
fn old_exe() -> PathBuf {
    install_dir().join("ghostwrite.old.exe")
}

/// Deletes the exe left over from an update, once nothing runs it.
pub fn remove_leftovers() {
    let _ = std::fs::remove_file(old_exe());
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
        set_reg_str(key, "DisplayVersion", &system::version());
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
    for attempt in 0..8 {
        match std::fs::copy(&src, &dest) {
            Ok(_) => {
                copied = true;
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                if attempt == 0 {
                    // An open app window, or an old copy that ignores the quit
                    // message, still holds the file.
                    let n = stop_installed_copies();
                    crate::config::log(&format!("update: closed {n} running copies of the old Ghostwrite"));
                }
                // Windows lets a running exe be renamed, so move it aside and
                // put the new one in its place. It's deleted on the next start.
                let _ = std::fs::remove_file(old_exe());
                if std::fs::rename(&dest, old_exe()).is_ok() {
                    if std::fs::copy(&src, &dest).is_ok() {
                        copied = true;
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
    if !copied {
        return Err(format!(
            "couldn't replace the old Ghostwrite ({last_err}). Restart your PC and run this again"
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
    refresh_icons();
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
    stop_installed_copies();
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

/// Windows keeps a cache of program icons, so a new app icon can take days to
/// show on the desktop, the taskbar and the Start menu. This asks Windows to
/// look again now.
pub fn refresh_icons() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    // ie4uinit is part of Windows; "-show" rebuilds the icon cache.
    if let Some(root) = std::env::var_os("SystemRoot") {
        let tool = PathBuf::from(root).join("System32").join("ie4uinit.exe");
        if tool.exists() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new(tool).arg("-show").creation_flags(CREATE_NO_WINDOW).spawn();
        }
    }
}
