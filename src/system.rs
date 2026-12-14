//! Small Windows helpers shared by the background app and the app window:
//! finding the running background app, start-with-Windows, open files, list apps.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Window class of the background app's (hidden) overlay window.
pub const OVERLAY_CLASS: PCWSTR = w!("GhostwriteOverlay");
/// Title of the app window, used to bring it forward instead of opening two.
pub const SETTINGS_TITLE: &str = "Ghostwrite";
/// Sent to the background app after the settings file changes.
pub const WM_APP_RELOAD: u32 = WM_APP + 20;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The background app's window, if it is running.
pub fn background_window() -> Option<HWND> {
    unsafe {
        let h = FindWindowW(OVERLAY_CLASS, PCWSTR::null()).ok()?;
        if h.0.is_null() {
            None
        } else {
            Some(h)
        }
    }
}

pub fn background_running() -> bool {
    background_window().is_some()
}

/// Tells the background app to re-read its settings.
pub fn notify_reload() {
    if let Some(h) = background_window() {
        unsafe {
            let _ = PostMessageW(h, WM_APP_RELOAD, WPARAM(0), LPARAM(0));
        }
    }
}

/// Starts the background app.
pub fn start_background() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--background").spawn();
    }
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    let u = wide(url);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(u.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Opens the app window, or brings it forward if it is already open.
pub fn open_settings() {
    unsafe {
        let title = wide(SETTINGS_TITLE);
        if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            if !h.0.is_null() {
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
                return;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

/// Opens a file in Notepad.
pub fn open_in_notepad(path: &std::path::Path) {
    let p = wide(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(None, w!("open"), w!("notepad.exe"), PCWSTR(p.as_ptr()), None, SW_SHOWNORMAL);
    }
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Ghostwrite");

/// Whether Ghostwrite starts when you sign in (a value in your user Run key).
pub fn autostart_enabled() -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &mut key).is_err() {
            return false;
        }
        let found = RegQueryValueExW(key, RUN_VALUE, None, None, None, None).is_ok();
        let _ = RegCloseKey(key);
        found
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if on {
            // Point at the installed copy, started quietly in the tray.
            let exe = if crate::install::is_installed() {
                Ok(crate::install::installed_exe())
            } else {
                std::env::current_exe()
            };
            if let Ok(exe) = exe {
                let v = wide(&format!("\"{}\" --background", exe.to_string_lossy()));
                let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
                let _ = RegSetValueExW(key, RUN_VALUE, 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, RUN_VALUE);
        }
        let _ = RegCloseKey(key);
    }
    // setup.cmd may have added a Startup-folder shortcut; keep one way only.
    if !on {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let lnk = std::path::PathBuf::from(appdata)
                .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Ghostwrite.lnk");
            let _ = std::fs::remove_file(lnk);
        }
    }
}

/// Process names of apps that have a visible window right now, for the app picker.
pub fn running_apps() -> Vec<String> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let list = &mut *(lp.0 as *mut Vec<u32>);
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            list.push(pid);
        }
        BOOL(1)
    }
    let mut pids: Vec<u32> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut pids as *mut _ as isize));
    }
    let mut names: Vec<String> = pids
        .into_iter()
        .map(crate::uia::process_name)
        .filter(|n| !n.is_empty() && n != "ghostwrite.exe" && n != "explorer.exe")
        .collect();
    names.sort();
    names.dedup();
    names
}

/// A plain Windows message box, for errors before any window exists.
pub fn error_box(title: &str, text: &str) {
    let t = wide(title);
    let b = wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(b.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONWARNING);
    }
}

pub fn info_box(title: &str, text: &str) {
    let t = wide(title);
    let b = wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(b.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONINFORMATION);
    }
}

/// Version shown to the user, e.g. "0.1.0 (build 12)".
pub fn version() -> String {
    format!("{} (build {})", env!("CARGO_PKG_VERSION"), env!("GHOSTWRITE_BUILD"))
}

/// Where new builds are published (GitHub Releases of the private repo; needs your GitHub sign-in).
pub const RELEASES_URL: &str = "https://github.com/lordjoshuamill/ghostwrite/releases/latest";

// ------------------------------------------------- web-based apps (WebView2) ---
//
// WhatsApp, Teams and other apps built on WebView2 only share their text boxes
// with Windows when accessibility is switched on for them. This browser flag,
// set for your Windows account, does that for every WebView2 app started after it.

const ENV_KEY: PCWSTR = w!("Environment");
const WEBVIEW_ARGS: PCWSTR = w!("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS");
const A11Y_FLAG: &str = "--force-renderer-accessibility";

fn read_webview_args() -> String {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, ENV_KEY, 0, KEY_READ, &mut key).is_err() {
            return String::new();
        }
        let mut buf = vec![0u16; 4096];
        let mut size = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(key, WEBVIEW_ARGS, None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut size)).is_ok();
        let _ = RegCloseKey(key);
        if !ok {
            return String::new();
        }
        let n = (size as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        s.trim_end_matches('\0').to_string()
    }
}

pub fn web_apps_enabled() -> bool {
    read_webview_args().split_whitespace().any(|a| a == A11Y_FLAG)
}

/// Adds or removes the flag, keeping any other flags already set.
pub fn set_web_apps(on: bool) {
    let mut args: Vec<String> = read_webview_args()
        .split_whitespace()
        .filter(|a| *a != A11Y_FLAG)
        .map(String::from)
        .collect();
    if on {
        args.push(A11Y_FLAG.to_string());
    }
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, ENV_KEY, 0, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if args.is_empty() {
            let _ = RegDeleteValueW(key, WEBVIEW_ARGS);
        } else {
            let v = wide(&args.join(" "));
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            let _ = RegSetValueExW(key, WEBVIEW_ARGS, 0, REG_SZ, Some(bytes));
        }
        let _ = RegCloseKey(key);
        // Tell Windows the environment changed, so apps opened from now on get it.
        let env = wide("Environment");
        let mut result = 0usize;
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(env.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut result),
        );
    }
}
