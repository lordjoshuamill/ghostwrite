//! Ghostwrite (placeholder name): AI autocomplete in any Windows text field.
//!
//! Threads:
//! - main: message loop, keyboard and mouse hooks, the ghost-text overlay, the tray icon.
//! - worker: UI Automation reads and model requests, so the hooks never block.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod install;
mod learn;
mod memory;
mod llm;
mod settings_ui;
mod ui_kit;
mod system;
mod spell;
mod text;
mod uia;
mod update;
mod net;
mod emoji;
mod library;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock, RwLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_APP_ACTIVITY: u32 = WM_APP + 1; // wparam 1 = typing key (schedule a suggestion)
const WM_APP_SHOW: u32 = WM_APP + 2;
/// wparam: how many words to take (0 = the "words per Tab" setting).
const WM_APP_ACCEPT_WORD: u32 = WM_APP + 3;
const WM_APP_ACCEPT_ALL: u32 = WM_APP + 4;
const WM_APP_DISMISS: u32 = WM_APP + 5;
const WM_APP_FORCE: u32 = WM_APP + 6;
const WM_APP_TRAY: u32 = WM_APP + 7;

const TIMER_DEBOUNCE: usize = 1;
const TIMER_WATCH: usize = 2;
/// A moment after a key, check whether the shown suggestion still fits.
const TIMER_QUICK: usize = 3;
/// Steps the fade-in of a new suggestion.
const TIMER_FADE: usize = 4;
/// Writes one log line for a burst of extra accept presses.
const TIMER_HELD_BACK: usize = 6;
/// Hides a suggestion that no longer fits (wparam = generation).
const WM_APP_HIDE_IF: u32 = WM_APP + 8;
/// A moment after space or punctuation, check the word just finished.
const TIMER_SPELL: usize = 5;
/// The worker found a typo to fix (details in PENDING_FIX).
const WM_APP_CORRECT: u32 = WM_APP + 9;
/// Backspace right after a fix: put the original word back.
const WM_APP_UNDO_FIX: u32 = WM_APP + 10;
/// The hook kept an extra Tab (or Ctrl+Right, or the key above Tab) from reaching the app.
const WM_APP_HELD_BACK: u32 = WM_APP + 11;
/// Worker jobs: a suggestion, a quick type-through check, or a spelling check.
const JOB_SUGGEST: u8 = 0;
const JOB_QUICK: u8 = 1;
const JOB_SPELL: u8 = 2;
/// Check that a typo fix showed up in the app.
const JOB_FIX_CHECK: u8 = 3;
/// Rewrite the selection, or the sentence before the caret.
const JOB_REWRITE: u8 = 4;
/// "Suggest now": no minimum length, and a reply starter in an empty box.
const JOB_FORCE: u8 = 5;

const MENU_TOGGLE: usize = 100;
const MENU_CONFIG: usize = 101;
const MENU_QUIT: usize = 102;
const MENU_LOG: usize = 103;
const MENU_OPEN: usize = 104;
const MENU_UPDATE: usize = 105;
const MENU_PAUSE: usize = 106;
const MENU_THIS_APP: usize = 107;
/// "Turn back on in ..." for apps that went quiet: this plus the app's place in QUIET_APPS.
const MENU_QUIET_BASE: usize = 120;

/// The rewrite key was pressed.
const WM_APP_REWRITE: u32 = WM_APP + 14;

/// Suggestions and fixes are paused until this time (ms since 1970).
static PAUSE_UNTIL: AtomicU64 = AtomicU64::new(0);
const PAUSE_MS: u64 = 60 * 60 * 1000;
/// The app of the last text box read, for "Turn off in ..." in the tray menu.
static LAST_APP: Mutex<String> = Mutex::new(String::new());
/// The app the shown suggestion is for, so taking it counts there.
static LAST_SHOWN_APP: Mutex<String> = Mutex::new(String::new());
/// Fresh suggestions shown in a row, per app, without any being taken.
static IGNORED: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());
/// Apps where Ghostwrite went quiet because its suggestions kept being skipped.
static QUIET_APPS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Skipped suggestions in a row before Ghostwrite goes quiet in an app.
const QUIET_AFTER: u32 = 25;

/// The keys picked in Shortcuts, kept here so the keyboard hook never waits
/// on the settings lock.
static K_WORD: AtomicU8 = AtomicU8::new(KEY_TAB);
static K_ALL: AtomicU8 = AtomicU8::new(KEY_ABOVE_TAB);
static K_NOW: AtomicU8 = AtomicU8::new(KEY_CTRL_ABOVE_TAB);
static K_REWRITE: AtomicU8 = AtomicU8::new(KEY_CTRL_SHIFT_SPACE);
const KEY_OFF: u8 = 0;
const KEY_TAB: u8 = 1;
const KEY_SHIFT_TAB: u8 = 2;
const KEY_RIGHT: u8 = 3;
const KEY_ABOVE_TAB: u8 = 4;
const KEY_END: u8 = 5;
const KEY_CTRL_ABOVE_TAB: u8 = 6;
const KEY_CTRL_SPACE: u8 = 7;
const KEY_ALT_SLASH: u8 = 8;
const KEY_CTRL_SHIFT_SPACE: u8 = 9;
const KEY_ALT_SHIFT_R: u8 = 10;

fn key_code(name: &str) -> u8 {
    match name {
        "tab" => KEY_TAB,
        "shift_tab" => KEY_SHIFT_TAB,
        "right" => KEY_RIGHT,
        "backtick" => KEY_ABOVE_TAB,
        "end" => KEY_END,
        "ctrl_backtick" => KEY_CTRL_ABOVE_TAB,
        "ctrl_space" => KEY_CTRL_SPACE,
        "alt_slash" => KEY_ALT_SLASH,
        "ctrl_shift_space" => KEY_CTRL_SHIFT_SPACE,
        "alt_shift_r" => KEY_ALT_SHIFT_R,
        _ => KEY_OFF,
    }
}

fn apply_keys(c: &config::Config) {
    let or = |k: u8, d: u8| if k == KEY_OFF { d } else { k };
    K_WORD.store(or(key_code(&c.key_take_word), KEY_TAB), Ordering::SeqCst);
    K_ALL.store(or(key_code(&c.key_take_all), KEY_ABOVE_TAB), Ordering::SeqCst);
    K_NOW.store(or(key_code(&c.key_suggest_now), KEY_CTRL_ABOVE_TAB), Ordering::SeqCst);
    K_REWRITE.store(key_code(&c.key_rewrite), Ordering::SeqCst);
}

/// Whether this key press is `key`, with exactly its modifiers.
fn is_key(key: u8, vk: u32, above_tab: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    let only = |c: bool, s: bool, a: bool| ctrl == c && shift == s && alt == a;
    match key {
        KEY_TAB => vk == VK_TAB.0 as u32 && only(false, false, false),
        KEY_SHIFT_TAB => vk == VK_TAB.0 as u32 && only(false, true, false),
        KEY_RIGHT => vk == VK_RIGHT.0 as u32 && only(false, false, false),
        KEY_ABOVE_TAB => above_tab && only(false, false, false),
        KEY_END => vk == VK_END.0 as u32 && only(false, false, false),
        KEY_CTRL_ABOVE_TAB => above_tab && only(true, false, false),
        KEY_CTRL_SPACE => vk == VK_SPACE.0 as u32 && only(true, false, false),
        KEY_ALT_SLASH => vk == VK_OEM_2.0 as u32 && only(false, false, true),
        KEY_CTRL_SHIFT_SPACE => vk == VK_SPACE.0 as u32 && only(true, true, false),
        KEY_ALT_SHIFT_R => vk == 0x52 && only(false, true, true),
        _ => false,
    }
}

/// The small label drawn after a suggestion for the take-a-word key.
fn word_key_label() -> &'static str {
    match K_WORD.load(Ordering::SeqCst) {
        KEY_RIGHT => "\u{2192}",
        KEY_ABOVE_TAB => "`",
        _ => "tab",
    }
}

/// Which physical key a press is, for swallowing its release too.
fn swallow_bit(vk: u32, above_tab: bool) -> u32 {
    if vk == VK_TAB.0 as u32 {
        SW_TAB
    } else if above_tab {
        SW_ABOVE_TAB
    } else if vk == VK_RIGHT.0 as u32 {
        SW_RIGHT
    } else if vk == VK_ESCAPE.0 as u32 {
        SW_ESC
    } else if vk == VK_END.0 as u32 {
        SW_END
    } else if vk == VK_SPACE.0 as u32 {
        SW_SPACE
    } else if vk == VK_OEM_2.0 as u32 {
        SW_SLASH
    } else if vk == 0x52 {
        SW_R
    } else {
        0
    }
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Suggestions are on and not paused from the tray.
fn active() -> bool {
    ENABLED.load(Ordering::SeqCst) && epoch_ms() >= PAUSE_UNTIL.load(Ordering::SeqCst)
}

fn quiet_in(app: &str) -> bool {
    QUIET_APPS.lock().unwrap().iter().any(|a| a.eq_ignore_ascii_case(app))
}

/// Counts a fresh suggestion shown in `app`; after QUIET_AFTER in a row with
/// none taken, Ghostwrite goes quiet there and says so.
fn count_shown(app: &str) {
    let n = {
        let mut v = IGNORED.lock().unwrap();
        match v.iter_mut().find(|(a, _)| a == app) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                v.push((app.to_string(), 1));
                1
            }
        }
    };
    if n >= QUIET_AFTER && cfg().quiet_when_ignored && !quiet_in(app) {
        QUIET_APPS.lock().unwrap().push(app.to_string());
        let name = app_label(app);
        config::log(&format!("went quiet in {app}: the last {QUIET_AFTER} suggestions there were skipped"));
        notify_later(
            &format!("Ghostwrite went quiet in {name}"),
            &format!("You skipped the last {QUIET_AFTER} suggestions there. Turn it back on from the tray menu."),
        );
    }
}

/// A suggestion was taken in `app`: it's wanted there.
fn count_taken(app: &str) {
    IGNORED.lock().unwrap().retain(|(a, _)| a != app);
}

/// "WhatsApp" for "whatsapp.root.exe", or the program name itself.
fn app_label(exe: &str) -> String {
    let n = text::friendly_app_name(exe);
    if n.is_empty() { exe.to_string() } else { n }
}

/// After the hook keeps an Alt shortcut from the app, a harmless key press
/// stops the app from opening its menu bar when Alt is let go.
fn mask_alt() {
    let inputs: Vec<INPUT> = [false, true]
        .iter()
        .map(|&up| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    time: 0,
                    dwExtraInfo: INJECT_TAG,
                },
            },
        })
        .collect();
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// The background check found a build to announce (details in UPDATE_READY).
const WM_APP_UPDATE_READY: u32 = WM_APP + 12;
/// Show the notification waiting in NOTE (sent from other threads).
const WM_APP_NOTE: u32 = WM_APP + 13;
/// Sent by the tray icon when its notification is clicked.
const NIN_BALLOON_USER_CLICK: u32 = WM_USER + 5;

/// A newer build the background check found, offered in the tray menu.
static UPDATE_READY: Mutex<Option<update::Release>> = Mutex::new(None);
/// The last notification shown was the "new build" one, so a click on it installs.
static UPDATE_BALLOON: AtomicBool = AtomicBool::new(false);
/// An update is downloading or installing from the tray.
static UPDATING: AtomicBool = AtomicBool::new(false);
/// A notification for the main thread to show: title and body.
static NOTE: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Tag on our own injected keystrokes so the hook can tell them apart.
const INJECT_TAG: usize = 0x4757_5254; // "GWRT"
const SCAN_KEY_ABOVE_TAB: u32 = 0x29;

static OVERLAY: AtomicIsize = AtomicIsize::new(0);
/// The foreground window when the shown suggestion was made. Accept keys are
/// only taken while the same window is in front, so they never type elsewhere.
static FG_AT_SHOW: AtomicIsize = AtomicIsize::new(0);
/// After an accept the grey text hides until the app shows the typed words and
/// the rest is drawn at the new caret. Until this time (ms on `now_ms`), Tab and
/// the other accept keys still belong to Ghostwrite, so quick repeated presses
/// keep taking words instead of leaking into the app as real Tabs.
static CLAIM_UNTIL: AtomicU64 = AtomicU64::new(0);
/// Keys whose key-down the hook swallowed, so their key-up is swallowed too.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
const SW_TAB: u32 = 1;
const SW_ABOVE_TAB: u32 = 2;
const SW_RIGHT: u32 = 4;
const SW_ESC: u32 = 8;
const SW_END: u32 = 16;
const SW_SPACE: u32 = 32;
const SW_SLASH: u32 = 64;
const SW_R: u32 = 128;
/// How long accept keys stay claimed after taking words, while more is left.
const CLAIM_MORE_MS: u64 = 1500;
/// After the last word is taken (or an extra press), how long extra presses are
/// still absorbed before Tab behaves normally again.
const CLAIM_DONE_MS: u64 = 600;
static VISIBLE: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(true);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static STATE: OnceLock<Mutex<Shown>> = OnceLock::new();
/// Requests for the worker: a generation, and whether it is a quick check that
/// only follows the shown suggestion as you type (no model call).
static WORKER: OnceLock<Mutex<Sender<(u64, u8)>>> = OnceLock::new();
/// Counts real key presses, so a fix is only applied, or undone, when nothing
/// was typed in between.
static KEY_SEQ: AtomicU64 = AtomicU64::new(0);
/// The key count when the current spelling check was asked for.
static SPELL_SEQ: AtomicU64 = AtomicU64::new(0);

/// A typo fix: the word as typed, what replaced it, and the space or
/// punctuation after it.
#[derive(Clone)]
struct Fix {
    original: String,
    corrected: String,
    tail: String,
    seq: u64,
}
/// Found by the worker, waiting to be typed by the main thread.
static PENDING_FIX: Mutex<Option<Fix>> = Mutex::new(None);
/// The last fix typed, which Backspace can undo until another key is pressed.
static LAST_FIX: Mutex<Option<Fix>> = Mutex::new(None);
/// Words you put back with Backspace; not corrected again until Ghostwrite restarts.
static KEEP_WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Apps that were recently slow to show text Ghostwrite typed, and when.
/// Autocorrect waits in them: Backspacing and retyping in an app that is
/// behind can mix the fix into the letters you type next.
static SLOW_APPS: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());
/// How long autocorrect waits in an app after it was slow.
const SLOW_APP_PAUSE: std::time::Duration = std::time::Duration::from_secs(30);
/// The fixed word (with the space or punctuation after it) that the app should show next.
static FIX_CHECK: Mutex<Option<String>> = Mutex::new(None);

fn mark_slow(process: &str) {
    let mut v = SLOW_APPS.lock().unwrap();
    v.retain(|(p, _)| p != process);
    v.push((process.to_string(), std::time::Instant::now()));
}

fn recently_slow(process: &str) -> bool {
    SLOW_APPS
        .lock()
        .unwrap()
        .iter()
        .any(|(p, at)| p == process && at.elapsed() < SLOW_APP_PAUSE)
}

/// Current overlay opacity, for the fade-in.
static ALPHA: AtomicU64 = AtomicU64::new(255);
static CFG: OnceLock<RwLock<config::Config>> = OnceLock::new();
static CFG_VERSION: AtomicU64 = AtomicU64::new(0);
/// Counts accepts, so the worker knows to wait for the app to show the typed text.
static ACCEPT_SEQ: AtomicU64 = AtomicU64::new(0);
/// Extra accept presses absorbed in the current burst (for the log).
static HELD_BACK: AtomicU64 = AtomicU64::new(0);
/// What the last accept typed.
static ACCEPTED: Mutex<String> = Mutex::new(String::new());

/// Milliseconds since Ghostwrite started.
fn now_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Stores a suggestion to show, unless something newer (a key, an accept) has
/// happened since the worker started on it. Checked under the lock, so an old
/// result can never replace the rest of a suggestion you are tabbing through.
fn set_shown(gen: u64, text: String, anchor: uia::Anchor) -> bool {
    let mut st = state();
    if gen != GENERATION.load(Ordering::SeqCst) {
        return false;
    }
    st.text = text;
    st.anchor = Some(anchor);
    st.replace = None;
    st.caret_at_show = uia::system_caret();
    st.fg_at_show = foreground();
    FG_AT_SHOW.store(st.fg_at_show, Ordering::SeqCst);
    true
}

/// Like set_shown, for a rewrite shown in a bubble under the line.
fn set_shown_replace(gen: u64, text: String, anchor: uia::Anchor, replace: Replace) -> bool {
    if !set_shown(gen, text, anchor) {
        return false;
    }
    state().replace = Some(replace);
    true
}

fn cfg() -> config::Config {
    CFG.get().map(|c| c.read().unwrap().clone()).unwrap_or_default()
}

#[derive(Default)]
struct Shown {
    text: String,
    anchor: Option<uia::Anchor>,
    caret_at_show: Option<RECT>,
    fg_at_show: isize,
    /// Set when the shown text is a rewrite that replaces text, not a continuation.
    replace: Option<Replace>,
}

/// A rewrite waiting to be taken: what it replaces.
#[derive(Clone)]
struct Replace {
    /// The text before the caret to Backspace over; empty when the rewrite
    /// replaces a selection (typing over a selection replaces it).
    old: String,
    /// The key count when it was read, so it's only typed if nothing changed.
    seq: u64,
}

fn state() -> std::sync::MutexGuard<'static, Shown> {
    STATE.get_or_init(|| Mutex::new(Shown::default())).lock().unwrap()
}

fn overlay() -> HWND {
    HWND(OVERLAY.load(Ordering::SeqCst) as *mut _)
}

fn post(msg: u32, wparam: usize) {
    unsafe {
        let _ = PostMessageW(overlay(), msg, WPARAM(wparam), LPARAM(0));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);

    if has("--selftest") {
        match settings_ui::selftest() {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                config::log(&format!("self-test failed: {e}"));
                std::process::exit(1);
            }
        }
    }
    if has("--update-selftest") {
        match update::selftest() {
            Ok(m) => {
                config::log(&format!("update self-test: {m}"));
                std::process::exit(0)
            }
            Err(e) => {
                config::log(&format!("update self-test failed: {e}"));
                std::process::exit(1);
            }
        }
    }
    if has("--library-selftest") {
        match library::selftest() {
            Ok(m) => {
                config::log(&format!("library self-test: {m}"));
                std::process::exit(0)
            }
            Err(e) => {
                config::log(&format!("library self-test failed: {e}"));
                std::process::exit(1);
            }
        }
    }
    if has("--uninstall") {
        install::uninstall_flow();
        return;
    }
    if has("--settings") {
        let _ = settings_ui::run(settings_ui::Mode::Settings);
        return;
    }
    if has("--install-silent") {
        // Started by the in-app updater: install over the old copy, keeping the
        // desktop icon and start-with-Windows as they were, then reopen the window.
        let desktop = install::desktop_shortcut().map(|p| p.exists()).unwrap_or(true);
        let autostart = system::autostart_enabled();
        match install::install(desktop, autostart) {
            Ok(()) => {
                config::log(&format!("updated to {}", system::version()));
                // Started with no arguments, the installed copy runs suggestions
                // in the background again and opens its window.
                let _ = std::process::Command::new(install::installed_exe()).spawn();
            }
            Err(e) => {
                config::log(&format!("update failed: {e}"));
                system::error_box("Ghostwrite", &format!("The update couldn't be installed: {e}"));
            }
        }
        return;
    }
    if has("--install-window") {
        let _ = settings_ui::run(settings_ui::Mode::Installer);
        return;
    }
    // A downloaded copy that isn't installed yet opens the install window.
    if !has("--background") && !install::running_from_install() {
        let _ = settings_ui::run(settings_ui::Mode::Installer);
        return;
    }
    // Clear away the exe an update moved aside, if nothing runs it any more.
    install::remove_leftovers();
    // Opened by the user (shortcut or Start menu): show the window too.
    let opened_by_user = !has("--background");
    // One background copy at a time.
    if system::background_running() {
        system::open_settings();
        return;
    }
    let first_run = !config::exists();
    let cfg = config::load();
    ENABLED.store(cfg.enabled, Ordering::SeqCst);
    apply_keys(&cfg);
    CFG.set(RwLock::new(cfg.clone())).ok();
    config::log(&format!("ghostwrite {} starting", system::version()));
    if first_run || opened_by_user {
        system::open_settings();
    }

    // Worker thread: owns UI Automation and the model client.
    let (tx, rx) = channel::<(u64, u8)>();
    WORKER.set(Mutex::new(tx)).ok();
    let wcfg = cfg.clone();
    std::thread::spawn(move || worker(wcfg, rx));

    unsafe {
        // Work in real pixels so UI Automation and window positions agree on high-DPI screens.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let class = system::OVERLAY_CLASS;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class,
            w!("Ghostwrite overlay"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            hinst,
            None,
        )
        .expect("create overlay window");
        OVERLAY.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);

        add_tray(hwnd);
        config::log("tray icon added, keyboard and mouse hooks starting");

        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), hinst, 0).expect("keyboard hook");
        let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), hinst, 0).expect("mouse hook");
        SetTimer(hwnd, TIMER_WATCH, 150, None);
        config::log("running");
        let tab_says = match cfg.tab_words.clamp(1, 3) {
            1 => "Tab takes the next word.".to_string(),
            n => format!("Tab takes the next {n} words."),
        };
        notify(hwnd, "Ghostwrite is running", &format!("Type in any app and pause. {tab_says}"));
        std::thread::spawn(update_watch);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(kb);
        let _ = UnhookWindowsHookEx(ms);
        remove_tray(hwnd);
    }
    // End the whole process now, even if the worker is in the middle of a
    // request, so nothing is left running after Quit.
    std::process::exit(0);
}

// ---------------------------------------------------------------- worker ---

fn worker(mut cfg: config::Config, rx: std::sync::mpsc::Receiver<(u64, u8)>) {
    let reader = match uia::Reader::new() {
        Ok(r) => r,
        Err(e) => {
            config::log(&format!("UI Automation unavailable: {e}"));
            return;
        }
    };
    let mut speller = spell::Speller::new(&cfg.spelling);
    match &speller {
        Some(sp) => config::log(&format!("autocorrect ready ({})", sp.language)),
        None => config::log("autocorrect unavailable: Windows has no spelling dictionary here"),
    }
    let mut llm = llm::Llm::new(cfg.clone());
    llm.warm_up();
    let mut cfg_version = CFG_VERSION.load(Ordering::SeqCst);
    // What learning has kept so far (only read and written when learning is on).
    let mut mem = if cfg.learning { memory::load() } else { learn::Memory::default() };
    let mut unsaved = 0usize;
    let mut last_save = std::time::Instant::now();

    // Last prediction, so typing along with a suggestion doesn't call the model again.
    let mut last_ctx = String::new();
    let mut last_sugg = String::new();
    let mut seen_accept = ACCEPT_SEQ.load(Ordering::SeqCst);

    while let Ok(first) = rx.recv() {
        let mut jobs = vec![first];
        while let Ok(j) = rx.try_recv() {
            jobs.push(j);
        }
        if jobs.iter().any(|j| j.1 == JOB_FIX_CHECK) {
            verify_fix(&reader);
        }
        // A spelling check never gets skipped; of the rest, only the newest matters.
        if jobs.iter().any(|j| j.1 == JOB_SPELL) && active() {
            let now_cfg = crate::cfg();
            // :fire: and a space becomes 🔥; otherwise, check the word's spelling.
            let emoji_done = now_cfg.emoji && check_emoji(&reader, &now_cfg);
            if !emoji_done && now_cfg.autocorrect {
                if let Some(sp) = &speller {
                    check_spelling(&reader, sp, &now_cfg);
                }
            }
        }
        let Some(&(gen, mode)) = jobs.iter().rev().find(|j| j.1 != JOB_SPELL && j.1 != JOB_FIX_CHECK) else { continue };
        let quick = mode == JOB_QUICK;
        if gen != GENERATION.load(Ordering::SeqCst) || !active() {
            continue;
        }
        // Settings changed in the app window: pick them up.
        let v = CFG_VERSION.load(Ordering::SeqCst);
        if v != cfg_version {
            cfg_version = v;
            let new_cfg = crate::cfg();
            let model_changed = new_cfg.model != cfg.model || new_cfg.ollama_url != cfg.ollama_url;
            if model_changed {
                last_ctx.clear();
                last_sugg.clear();
            }
            // Read the saved file again, so "Forget what it learned" in the app
            // window also clears what this copy holds. Turning learning off drops it.
            mem = if new_cfg.learning { memory::load() } else { learn::Memory::default() };
            unsaved = 0;
            if new_cfg.spelling != cfg.spelling {
                speller = spell::Speller::new(&new_cfg.spelling);
                if let Some(sp) = &speller {
                    config::log(&format!("spelling is now {}", sp.language));
                }
            }
            cfg = new_cfg;
            llm = llm::Llm::new(cfg.clone());
            if model_changed {
                llm.warm_up();
            }
        }
        let started = std::time::Instant::now();
        let mut info = match reader.read(cfg.context_chars) {
            Ok(i) => i,
            Err(why) => {
                let why = why.to_string();
                let web_app = ["whatsapp", "ms-teams", "olk.exe", "msedgewebview2"].iter().any(|a| why.contains(a));
                if web_app && !system::web_apps_enabled() {
                    config::log(&format!("no suggestion: {why} (the web-based apps switch in Apps is off)"));
                } else {
                    config::log(&format!("no suggestion: {why}"));
                }
                continue;
            }
        };
        if !info.process.eq_ignore_ascii_case("ghostwrite.exe") {
            *LAST_APP.lock().unwrap() = info.process.clone();
        }
        if mode == JOB_REWRITE {
            rewrite(&reader, &llm, &info, gen);
            last_ctx.clear();
            last_sugg.clear();
            continue;
        }
        // Right after Tab, the app may not show the typed words yet. Reading too
        // early made the same suggestion show (and get typed) again, so wait
        // until the field ends with what was just typed.
        let accept_now = ACCEPT_SEQ.load(Ordering::SeqCst);
        if accept_now != seen_accept {
            seen_accept = accept_now;
            let typed = ACCEPTED.lock().unwrap().trim_end().to_string();
            let mut caught_up = typed.is_empty() || info.before.ends_with(&typed);
            for _ in 0..10 {
                if caught_up {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
                if let Ok(i) = reader.read(cfg.context_chars) {
                    info = i;
                }
                caught_up = info.before.ends_with(&typed);
            }
            if !caught_up {
                config::log(&format!("no suggestion: the app hadn't shown the accepted words yet ({})", info.process));
                last_ctx.clear();
                last_sugg.clear();
                continue;
            }
            if gen != GENERATION.load(Ordering::SeqCst) {
                continue;
            }
        }
        if quick {
            // Typing through a shown suggestion: keep the part that still fits,
            // without asking the model. Anything else hides it until the pause.
            let kept = text::reuse(&last_ctx, &last_sugg, &info.before);
            match kept {
                Some(s) if set_shown(gen, s.clone(), info.anchor) => post(WM_APP_SHOW, gen as usize),
                _ => post(WM_APP_HIDE_IF, gen as usize),
            }
            continue;
        }
        if cfg.excluded_apps.iter().any(|a| a.eq_ignore_ascii_case(&info.process)) {
            config::log(&format!("no suggestion: {} is on the excluded list", info.process));
            continue;
        }
        let forced = mode == JOB_FORCE;
        if quiet_in(&info.process) && !forced {
            config::log(&format!("no suggestion: Ghostwrite went quiet in {} (turn it back on from the tray)", info.process));
            continue;
        }
        let chars = info.before.trim().chars().count();
        // "Suggest now" in an empty box: an opening line for a reply.
        if forced && chars == 0 {
            if !cfg.reply_starter {
                config::log("no suggestion: the box is empty (reply starters are off)");
                continue;
            }
            let Some(convo) = reader.conversation(1200) else {
                config::log(&format!("reply starter: no conversation to read in {}", info.process));
                continue;
            };
            let Some(line) = llm.reply(&convo, &info.process) else {
                config::log(&format!("reply starter: the model returned nothing ({})", info.process));
                continue;
            };
            let line = match &speller {
                Some(sp) if cfg.spelling == "en-GB" || cfg.spelling == "en-US" => match_spelling(sp, &line),
                _ => line,
            };
            last_ctx.clear();
            last_sugg.clear();
            if set_shown(gen, line, info.anchor) {
                *LAST_SHOWN_APP.lock().unwrap() = info.process.clone();
                config::log(&format!("reply starter ready ({})", info.process));
                post(WM_APP_SHOW, gen as usize);
            }
            continue;
        }
        if chars < cfg.min_context_chars && !forced {
            config::log(&format!("no suggestion: only {chars} characters in the field so far ({})", info.process));
            continue;
        }

        let examples = if cfg.learning {
            if mem.observe(&info.before, &info.process) > 0 {
                unsaved += 1;
            }
            if unsaved > 0 && (unsaved >= 3 || last_save.elapsed().as_secs() > 30) {
                memory::save(&mem);
                unsaved = 0;
                last_save = std::time::Instant::now();
            }
            mem.relevant(&info.before, &info.process, 3)
        } else {
            Vec::new()
        };
        let reused = text::reuse(&last_ctx, &last_sugg, &info.before);
        let fresh = reused.is_none();
        let sugg = match reused {
            Some(s) => s,
            None => {
                let Some(s) = llm.complete(&info.before, &info.process, &info.window_title, &examples) else {
                    config::log(&format!("no suggestion: the model returned nothing ({})", info.process));
                    continue;
                };
                // The spelling picked in General, for words the model spells the other way.
                let s = match &speller {
                    Some(sp) if cfg.spelling == "en-GB" || cfg.spelling == "en-US" => match_spelling(sp, &s),
                    _ => s,
                };
                last_ctx = info.before.clone();
                last_sugg = s.clone();
                s
            }
        };
        if sugg.is_empty() || !set_shown(gen, sugg, info.anchor) {
            continue;
        }
        *LAST_SHOWN_APP.lock().unwrap() = info.process.clone();
        if fresh {
            count_shown(&info.process);
        }
        let place = match info.anchor {
            uia::Anchor::Caret(_) => "at the caret",
            uia::Anchor::Below(_) => "under the field (caret not found)",
        };
        config::log(&format!(
            "suggestion ready in {} ms, shown {place} ({})",
            started.elapsed().as_millis(),
            info.process
        ));
        post(WM_APP_SHOW, gen as usize);
    }
}

/// Respells words of `s` the picked dictionary marks wrong but can fix with
/// one small change ("color" to "colour" in British English).
fn match_spelling(sp: &spell::Speller, s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.chars().count() >= 4 && word.chars().all(|c| c.is_alphabetic()) && !sp.is_correct(word) {
            if let Some(fixed) = text::pick_correction(word, &sp.suggest(word)) {
                if text::edit_distance(&word.to_lowercase(), &fixed.to_lowercase()) <= 2 {
                    out.push_str(&fixed);
                    word.clear();
                    return;
                }
            }
        }
        out.push_str(word);
        word.clear();
    };
    for ch in s.chars() {
        if ch.is_alphabetic() {
            word.push(ch);
        } else {
            flush(&mut word, &mut out);
            out.push(ch);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Replaces a finished :shortcode: before the caret with its emoji. True when
/// one was found, so the spelling check leaves it alone.
fn check_emoji(reader: &uia::Reader, cfg: &config::Config) -> bool {
    let seq = SPELL_SEQ.load(Ordering::SeqCst);
    let Ok(info) = reader.read(60) else { return false };
    if cfg.excluded_apps.iter().any(|a| a.eq_ignore_ascii_case(&info.process)) {
        return false;
    }
    let Some((code, emoji, tail)) = emoji::finished_shortcode(&info.before) else { return false };
    if KEEP_WORDS.lock().unwrap().contains(&code.to_lowercase()) {
        return true;
    }
    *PENDING_FIX.lock().unwrap() = Some(Fix { original: code, corrected: emoji.to_string(), tail, seq });
    post(WM_APP_CORRECT, 0);
    true
}

/// Rewrites the selected text, or the sentence before the caret, and shows
/// the new version in a bubble under the line. Taking it replaces the old.
fn rewrite(reader: &uia::Reader, llm: &llm::Llm, info: &uia::FieldInfo, gen: u64) {
    let seq = KEY_SEQ.load(Ordering::SeqCst);
    if cfg().excluded_apps.iter().any(|a| a.eq_ignore_ascii_case(&info.process)) {
        config::log(&format!("rewrite: {} is on the excluded list", info.process));
        return;
    }
    let (source, old) = match reader.selection(600) {
        Some(sel) => (sel, String::new()),
        None => match text::last_sentence(&info.before) {
            Some(sentence) => (sentence.clone(), sentence),
            None => {
                config::log(&format!("rewrite: nothing selected and no sentence before the caret ({})", info.process));
                notify_later("Nothing to rewrite", "Select some text, or put the cursor at the end of a sentence, then try again.");
                return;
            }
        },
    };
    if source.chars().count() > 600 {
        notify_later("That's a lot to rewrite", "Ghostwrite rewrites up to a few sentences at a time. Select less and try again.");
        return;
    }
    let started = std::time::Instant::now();
    let Some(new) = llm.rewrite(&source) else {
        config::log(&format!("rewrite: the model had no change ({})", info.process));
        notify_later("Ghostwrite has no change to suggest", "That text already reads well, or the model didn't answer. Try again in a moment.");
        return;
    };
    let new = text::keep_spacing(&source, &new);
    // Under the line, in a bubble, so it doesn't cover the text it replaces.
    let anchor = match info.anchor {
        uia::Anchor::Caret(r) => uia::Anchor::Below(RECT { left: r.left.saturating_sub(40), top: r.top, right: r.right, bottom: r.bottom }),
        a => a,
    };
    if set_shown_replace(gen, new, anchor, Replace { old, seq }) {
        config::log(&format!("rewrite ready in {} ms ({})", started.elapsed().as_millis(), info.process));
        post(WM_APP_SHOW, gen as usize);
    }
}

/// Looks at the word just finished and, if Windows' spell checker finds a
/// close, safe correction, hands it to the main thread to type.
fn check_spelling(reader: &uia::Reader, sp: &spell::Speller, cfg: &config::Config) {
    let seq = SPELL_SEQ.load(Ordering::SeqCst);
    let Ok(info) = reader.read(80) else { return };
    if cfg.excluded_apps.iter().any(|a| a.eq_ignore_ascii_case(&info.process)) {
        return;
    }
    let Some((word, tail)) = text::finished_word(&info.before) else { return };
    if recently_slow(&info.process) {
        config::log(&format!("autocorrect: skipped a fix, {} was slow to show typed text a moment ago", info.process));
        return;
    }
    if KEEP_WORDS.lock().unwrap().contains(&word.to_lowercase()) || sp.is_correct(&word) {
        return;
    }
    let Some(corrected) = text::pick_correction(&word, &sp.suggest(&word)) else { return };
    *PENDING_FIX.lock().unwrap() = Some(Fix { original: word, corrected, tail, seq });
    post(WM_APP_CORRECT, 0);
}

/// Waits up to a second for the app to show a typo fix. If it doesn't, the
/// app is behind, and fixes pause there for a while so a late fix can't mix
/// with what you type next. Words typed after the fix don't matter here: the
/// fixed word only has to appear near the end.
fn verify_fix(reader: &uia::Reader) {
    let Some(expected) = FIX_CHECK.lock().unwrap().take() else { return };
    let mut process = String::new();
    for _ in 0..34 {
        if let Ok(info) = reader.read(120) {
            if info.before.contains(&expected) {
                return;
            }
            process = info.process;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    if !process.is_empty() {
        config::log(&format!("autocorrect: {process} hadn't shown the fix after 1 s, so fixes pause there for 30 s"));
        mark_slow(&process);
    }
}

fn request_suggestion() {
    send_request(JOB_SUGGEST);
}

fn send_request(mode: u8) {
    let gen = if mode == JOB_SPELL || mode == JOB_FIX_CHECK {
        GENERATION.load(Ordering::SeqCst)
    } else {
        GENERATION.fetch_add(1, Ordering::SeqCst) + 1
    };
    if let Some(tx) = WORKER.get() {
        let _ = tx.lock().unwrap().send((gen, mode));
    }
}

/// Backspace presses, `n` of them, ready for SendInput.
fn backspace_inputs(n: usize) -> Vec<INPUT> {
    let mut inputs: Vec<INPUT> = Vec::new();
    for _ in 0..n {
        for up in [false, true] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_BACK,
                        wScan: 0,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                        time: 0,
                        dwExtraInfo: INJECT_TAG,
                    },
                },
            });
        }
    }
    inputs
}

/// Replaces `old` (just before the caret) with `new`, and tells the worker to
/// expect the new text before it suggests again.
///
/// The Backspaces and the new text go to Windows in one batch. Sent as two,
/// a key you pressed in between could land between them, and the fix would
/// delete or mix in the wrong letters.
fn retype(old: &str, new: &str) {
    *ACCEPTED.lock().unwrap() = new.to_string();
    ACCEPT_SEQ.fetch_add(1, Ordering::SeqCst);
    let mut inputs = backspace_inputs(old.chars().count());
    inputs.extend(text_inputs(new));
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

// ----------------------------------------------------------------- hooks ---

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn is_typing_key(vk: u32) -> bool {
    matches!(vk,
        0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
        || vk == VK_SPACE.0 as u32
        || vk == VK_BACK.0 as u32
        || vk == VK_RETURN.0 as u32
}

fn is_modifier(vk: u32) -> bool {
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL]
        .iter()
        .any(|k| k.0 as u32 == vk)
}

/// Swallows the key-up of a key whose key-down was swallowed.
fn swallow_up(bit: u32) -> bool {
    SWALLOWED.fetch_and(!bit, Ordering::SeqCst) & bit != 0
}

unsafe extern "system" fn kb_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let msg = wparam.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let ours = kb.dwExtraInfo == INJECT_TAG;
        let vk = kb.vkCode;
        let above_tab = kb.scanCode == SCAN_KEY_ABOVE_TAB;

        // A key whose press we kept from the app: keep its release too, so the
        // app never sees half a key press.
        if up && !ours {
            let bit = swallow_bit(vk, above_tab);
            if bit != 0 && swallow_up(bit) {
                return LRESULT(1);
            }
        }

        if down && !ours && !is_modifier(vk) {
            let ctrl = key_down(VK_CONTROL);
            let alt = key_down(VK_MENU);
            let shift = key_down(VK_SHIFT);
            let win = key_down(VK_LWIN) || key_down(VK_RWIN);
            let altgr = ctrl && alt;

            if active() {
                // The "suggest now" key (Ctrl + key above Tab unless changed).
                if !win && is_key(K_NOW.load(Ordering::SeqCst), vk, above_tab, ctrl, shift, alt) {
                    SWALLOWED.fetch_or(swallow_bit(vk, above_tab), Ordering::SeqCst);
                    if alt {
                        mask_alt();
                    }
                    post(WM_APP_FORCE, 0);
                    return LRESULT(1);
                }
                // The rewrite key (Ctrl + Shift + Space unless changed).
                if !win && is_key(K_REWRITE.load(Ordering::SeqCst), vk, above_tab, ctrl, shift, alt) {
                    SWALLOWED.fetch_or(swallow_bit(vk, above_tab), Ordering::SeqCst);
                    if alt {
                        mask_alt();
                    }
                    post(WM_APP_REWRITE, 0);
                    return LRESULT(1);
                }

                // Accept keys only count in the window the suggestion was made
                // for. If another window came to the front, drop the suggestion
                // and let the key through untouched.
                let same_window = foreground() == FG_AT_SHOW.load(Ordering::SeqCst);
                let visible = VISIBLE.load(Ordering::SeqCst);
                if visible && !same_window {
                    post(WM_APP_DISMISS, 0);
                }
                let showing = visible && same_window;
                // Just after taking words, before the rest is drawn again.
                let claimed = !visible && same_window && now_ms() < CLAIM_UNTIL.load(Ordering::SeqCst);

                if (showing || claimed) && !alt && !win {
                    let right = vk == VK_RIGHT.0 as u32;
                    if is_key(K_WORD.load(Ordering::SeqCst), vk, above_tab, ctrl, shift, alt) {
                        SWALLOWED.fetch_or(swallow_bit(vk, above_tab), Ordering::SeqCst);
                        post(WM_APP_ACCEPT_WORD, 0);
                        return LRESULT(1);
                    }
                    if right && ctrl && !shift {
                        SWALLOWED.fetch_or(SW_RIGHT, Ordering::SeqCst);
                        post(WM_APP_ACCEPT_WORD, 1);
                        return LRESULT(1);
                    }
                    if is_key(K_ALL.load(Ordering::SeqCst), vk, above_tab, ctrl, shift, alt) {
                        SWALLOWED.fetch_or(swallow_bit(vk, above_tab), Ordering::SeqCst);
                        post(WM_APP_ACCEPT_ALL, 0);
                        return LRESULT(1);
                    }
                    if vk == VK_ESCAPE.0 as u32 && !ctrl {
                        SWALLOWED.fetch_or(SW_ESC, Ordering::SeqCst);
                        post(WM_APP_DISMISS, 0);
                        return LRESULT(1);
                    }
                }
                // Any other key ends the claim: Tab is a normal Tab again.
                CLAIM_UNTIL.store(0, Ordering::SeqCst);

                let plain = !(ctrl || alt || win);
                // Backspace straight after a typo fix puts the original word back.
                if vk == VK_BACK.0 as u32 && plain {
                    let undo = LAST_FIX
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|f| f.seq == KEY_SEQ.load(Ordering::SeqCst));
                    if undo {
                        post(WM_APP_UNDO_FIX, 0);
                        return LRESULT(1);
                    }
                }
                let typing = is_typing_key(vk) && (plain || altgr);
                // Space, full stop or comma finish a word: check its spelling.
                let ends_word = plain && !shift && (vk == VK_SPACE.0 as u32 || vk == VK_OEM_PERIOD.0 as u32 || vk == VK_OEM_COMMA.0 as u32);
                post(WM_APP_ACTIVITY, if ends_word { 2 } else { typing as usize });
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = wparam.0 as u32;
        if m == WM_LBUTTONDOWN || m == WM_RBUTTONDOWN || m == WM_MBUTTONDOWN || m == WM_MOUSEWHEEL {
            // A click can move the caret anywhere, so Tab is a normal Tab again.
            CLAIM_UNTIL.store(0, Ordering::SeqCst);
            if VISIBLE.load(Ordering::SeqCst) {
                post(WM_APP_DISMISS, 0);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

// --------------------------------------------------------------- typing ----

/// Types text into the focused app as Unicode keystrokes.
fn send_text(text: &str) {
    let inputs = text_inputs(text);
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Unicode keystrokes for `text`, ready for SendInput.
fn text_inputs(text: &str) -> Vec<INPUT> {
    let mut inputs: Vec<INPUT> = Vec::new();
    for unit in text.encode_utf16() {
        for up in [false, true] {
            let mut flags = KEYEVENTF_UNICODE;
            if up {
                flags |= KEYEVENTF_KEYUP;
            }
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: INJECT_TAG,
                    },
                },
            });
        }
    }
    inputs
}

/// True when a key you pressed has reached the hook but not yet been counted.
/// The app already has that key, so a typo fix now would Backspace over it.
unsafe fn key_waiting(hwnd: HWND) -> bool {
    let mut msg = MSG::default();
    PeekMessageW(&mut msg, hwnd, WM_APP_ACTIVITY, WM_APP_ACTIVITY, PM_NOREMOVE).as_bool()
}

fn hide() {
    VISIBLE.store(false, Ordering::SeqCst);
    unsafe {
        let _ = ShowWindow(overlay(), SW_HIDE);
    }
}

/// Takes words from the suggestion: `words` of them, or all of it.
///
/// What is left stays in memory, so the next Tab can take more straight away,
/// even before the app has shown the typed words and the grey text is drawn
/// again. Tab presses with nothing left are absorbed for a moment so a burst of
/// presses never spills into the app as real Tabs.
fn accept(words: Option<usize>) {
    let now = now_ms();
    // Only type into the window the suggestion was made for.
    if foreground() != FG_AT_SHOW.load(Ordering::SeqCst) {
        CLAIM_UNTIL.store(0, Ordering::SeqCst);
        hide();
        state().text.clear();
        return;
    }
    // A rewrite is taken whole, replacing the text it was made from.
    let replace = state().replace.take();
    if let Some(rep) = replace {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        let new = std::mem::take(&mut state().text);
        hide();
        CLAIM_UNTIL.store(now + CLAIM_DONE_MS, Ordering::SeqCst);
        if rep.seq != KEY_SEQ.load(Ordering::SeqCst) || new.is_empty() {
            config::log("rewrite: not typed, the text changed since it was made");
            return;
        }
        if rep.old.is_empty() {
            *ACCEPTED.lock().unwrap() = new.clone();
            ACCEPT_SEQ.fetch_add(1, Ordering::SeqCst);
            send_text(&new);
        } else {
            retype(&rep.old, &new);
        }
        count_taken(&LAST_SHOWN_APP.lock().unwrap());
        config::log("rewrite: taken");
        return;
    }
    let insert = {
        let mut st = state();
        // Anything the worker is still preparing is now out of date.
        GENERATION.fetch_add(1, Ordering::SeqCst);
        if st.text.trim().is_empty() {
            st.text.clear();
            String::new()
        } else {
            let (insert, rest) = match words {
                Some(n) => text::next_words(&st.text, n),
                None => (st.text.clone(), String::new()),
            };
            st.text = if rest.trim().is_empty() { String::new() } else { rest };
            insert
        }
    };
    hide();
    let more = !state().text.is_empty();
    CLAIM_UNTIL.store(now + if more { CLAIM_MORE_MS } else { CLAIM_DONE_MS }, Ordering::SeqCst);
    if insert.is_empty() {
        // Nothing left to take: this press was kept from the app on purpose.
        post(WM_APP_HELD_BACK, 0);
        return;
    }
    *ACCEPTED.lock().unwrap() = insert.clone();
    ACCEPT_SEQ.fetch_add(1, Ordering::SeqCst);
    send_text(&insert);
    config::add_words(insert.split_whitespace().count() as u64);
    count_taken(&LAST_SHOWN_APP.lock().unwrap());
    if !more && cfg().chain {
        // The whole suggestion is in: ask for the next one straight away
        // instead of waiting for a pause. The worker waits for the app to
        // show what was typed before it reads the box.
        unsafe {
            SetTimer(overlay(), TIMER_DEBOUNCE, 60, None);
        }
    }
    if more {
        // The worker sees the new text, matches it to the old suggestion and
        // shows the rest at the new caret without calling the model.
        unsafe {
            SetTimer(overlay(), TIMER_DEBOUNCE, 80, None);
        }
    }
}

// --------------------------------------------------------------- overlay ---

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_ACTIVITY => {
            KEY_SEQ.fetch_add(1, Ordering::SeqCst);
            if wparam.0 == 2 && (cfg().autocorrect || cfg().emoji) {
                SetTimer(hwnd, TIMER_SPELL, 30, None);
            }
            // Typing while a rewrite shows means you're keeping your own text.
            if state().replace.take().is_some() {
                hide();
                state().text.clear();
            }
            let wparam = WPARAM(if wparam.0 == 2 { 1 } else { wparam.0 });
            GENERATION.fetch_add(1, Ordering::SeqCst); // cancel anything in flight
            if wparam.0 == 1 && VISIBLE.load(Ordering::SeqCst) {
                // Keep the grey text up while you type through it. The key
                // reaches the app just after this, so check a moment later.
                SetTimer(hwnd, TIMER_QUICK, 20, None);
            } else {
                hide();
            }
            if wparam.0 == 1 {
                let ms = cfg().debounce_ms;
                SetTimer(hwnd, TIMER_DEBOUNCE, ms, None);
            } else {
                let _ = KillTimer(hwnd, TIMER_DEBOUNCE);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_QUICK => {
            let _ = KillTimer(hwnd, TIMER_QUICK);
            send_request(JOB_QUICK);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_FADE => {
            let a = (ALPHA.load(Ordering::SeqCst) + 52).min(255);
            ALPHA.store(a, Ordering::SeqCst);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a as u8, LWA_ALPHA);
            if a >= 255 {
                let _ = KillTimer(hwnd, TIMER_FADE);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_SPELL => {
            let _ = KillTimer(hwnd, TIMER_SPELL);
            SPELL_SEQ.store(KEY_SEQ.load(Ordering::SeqCst), Ordering::SeqCst);
            send_request(JOB_SPELL);
            LRESULT(0)
        }
        WM_APP_CORRECT => {
            let fix = PENDING_FIX.lock().unwrap().take();
            // Only if nothing was typed since the check; otherwise the
            // Backspaces would land in the next word.
            let fresh = |f: &Fix| f.seq == KEY_SEQ.load(Ordering::SeqCst) && !key_waiting(hwnd);
            if let Some(fix) = fix.filter(|f| fresh(f)) {
                hide();
                retype(&format!("{}{}", fix.original, fix.tail), &format!("{}{}", fix.corrected, fix.tail));
                config::log("autocorrect: fixed a typo");
                *FIX_CHECK.lock().unwrap() = Some(format!("{}{}", fix.corrected, fix.tail));
                send_request(JOB_FIX_CHECK);
                *LAST_FIX.lock().unwrap() = Some(fix);
            }
            LRESULT(0)
        }
        WM_APP_UNDO_FIX => {
            if let Some(fix) = LAST_FIX.lock().unwrap().take() {
                hide();
                retype(&format!("{}{}", fix.corrected, fix.tail), &format!("{}{}", fix.original, fix.tail));
                KEEP_WORDS.lock().unwrap().push(fix.original.to_lowercase());
                config::log("autocorrect: put a word back");
            }
            LRESULT(0)
        }
        WM_APP_HIDE_IF => {
            if wparam.0 as u64 == GENERATION.load(Ordering::SeqCst) {
                hide();
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_DEBOUNCE => {
            let _ = KillTimer(hwnd, TIMER_DEBOUNCE);
            request_suggestion();
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_WATCH => {
            // Hide if the user switched windows or the caret moved some other way.
            if VISIBLE.load(Ordering::SeqCst) {
                let st = state();
                let fg = GetForegroundWindow().0 as isize;
                let caret = uia::system_caret();
                let moved = match (st.caret_at_show, caret) {
                    (Some(a), Some(b)) => a.left != b.left || a.top != b.top,
                    _ => false,
                };
                drop(st);
                if fg != state().fg_at_show || moved {
                    hide();
                }
            }
            LRESULT(0)
        }
        WM_APP_FORCE => {
            hide();
            send_request(JOB_FORCE);
            LRESULT(0)
        }
        WM_APP_REWRITE => {
            hide();
            send_request(JOB_REWRITE);
            LRESULT(0)
        }
        WM_APP_SHOW => {
            if wparam.0 as u64 == GENERATION.load(Ordering::SeqCst) {
                show(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_ACCEPT_WORD => {
            // 0 means Tab: as many words as the "Words per Tab" setting.
            let n = if wparam.0 == 0 { cfg().tab_words.clamp(1, 3) } else { wparam.0 };
            accept(Some(n));
            LRESULT(0)
        }
        WM_APP_ACCEPT_ALL => {
            accept(None);
            LRESULT(0)
        }
        WM_APP_HELD_BACK => {
            HELD_BACK.fetch_add(1, Ordering::SeqCst);
            // One log line per burst, written once the burst is over.
            SetTimer(hwnd, TIMER_HELD_BACK, 1000, None);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_HELD_BACK => {
            let _ = KillTimer(hwnd, TIMER_HELD_BACK);
            let n = HELD_BACK.swap(0, Ordering::SeqCst);
            if n > 0 {
                config::log(&format!(
                    "kept {n} extra accept key press{} from reaching the app (the suggestion was already taken)",
                    if n == 1 { "" } else { "es" }
                ));
            }
            LRESULT(0)
        }
        WM_APP_DISMISS => {
            hide();
            CLAIM_UNTIL.store(0, Ordering::SeqCst);
            {
                let mut st = state();
                GENERATION.fetch_add(1, Ordering::SeqCst);
                st.text.clear();
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == NIN_BALLOON_USER_CLICK {
                if UPDATE_BALLOON.load(Ordering::SeqCst) {
                    config::log("update: notification clicked");
                    start_update();
                }
            } else if ev == WM_LBUTTONUP {
                system::open_settings();
            } else if ev == WM_RBUTTONUP {
                tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_READY => {
            let found = UPDATE_READY.lock().unwrap().clone();
            if let Some(rel) = found {
                notify(
                    hwnd,
                    &format!("Ghostwrite build {} is ready", rel.build),
                    "Click here to install it, or use Install update in the tray menu. Your settings stay.",
                );
                UPDATE_BALLOON.store(true, Ordering::SeqCst);
            }
            LRESULT(0)
        }
        WM_APP_NOTE => {
            if let Some((title, body)) = NOTE.lock().unwrap().take() {
                notify(hwnd, &title, &body);
            }
            LRESULT(0)
        }
        install::WM_APP_QUIT => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        system::WM_APP_RELOAD => {
            let new_cfg = config::load();
            ENABLED.store(new_cfg.enabled, Ordering::SeqCst);
            apply_keys(&new_cfg);
            if !new_cfg.enabled {
                hide();
            }
            if let Some(c) = CFG.get() {
                *c.write().unwrap() = new_cfg;
            }
            CFG_VERSION.fetch_add(1, Ordering::SeqCst);
            config::log("settings reloaded");
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct Look {
    hint_font: HFONT,
    hint: COLORREF,
    key_hint: bool,
    font: HFONT,
    bg: COLORREF,
    fg: COLORREF,
    mirror: bool,
}

unsafe fn look(anchor: &uia::Anchor) -> Look {
    let cfg = cfg();
    let (line_h, sample, mirror) = match anchor {
        uia::Anchor::Caret(r) => ((r.bottom - r.top).max(12), POINT { x: r.right + 3, y: (r.top + r.bottom) / 2 }, false),
        uia::Anchor::Below(_) => (20, POINT { x: 0, y: 0 }, true),
    };
    // Match the field's background so the suggestion looks like part of the text.
    let bg = if mirror {
        COLORREF(0x00F0F0F0)
    } else {
        let dc = GetDC(None);
        let c = GetPixel(dc, sample.x, sample.y);
        ReleaseDC(None, dc);
        if c.0 == 0xFFFF_FFFF { COLORREF(0x00FFFFFF) } else { c }
    };
    let (r, g, b) = ((bg.0 & 0xFF) as f32, ((bg.0 >> 8) & 0xFF) as f32, ((bg.0 >> 16) & 0xFF) as f32);
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    let target = if lum > 128.0 { 0.0 } else { 255.0 };
    let mix = |c: f32| (c + (target - c) * 0.5) as u32;
    let fg = COLORREF(mix(r) | (mix(g) << 8) | (mix(b) << 16));

    let mut name: Vec<u16> = cfg.font.encode_utf16().collect();
    name.push(0);
    let font = CreateFontW(
        -((line_h as f32 * 0.72) as i32),
        0, 0, 0,
        FW_NORMAL.0 as i32,
        0, 0, 0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        PCWSTR(name.as_ptr()),
    );
    // The key hint: smaller, semibold, in a softer grey than the suggestion.
    let hint_font = CreateFontW(
        -((line_h as f32 * 0.5).max(9.0) as i32),
        0, 0, 0,
        FW_SEMIBOLD.0 as i32,
        0, 0, 0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );
    let soft = |c: f32| (c + (target - c) * 0.28) as u32;
    let hint = COLORREF(soft(r) | (soft(g) << 8) | (soft(b) << 16));
    Look { font, hint_font, bg, fg, hint, mirror, key_hint: cfg.key_hint }
}

unsafe fn show(hwnd: HWND) {
    let (text, anchor) = {
        let st = state();
        (st.text.clone(), st.anchor)
    };
    let Some(anchor) = anchor else { return };
    if text.is_empty() {
        return;
    }
    let lk = look(&anchor);
    let dc = GetDC(hwnd);
    let old = SelectObject(dc, lk.font);
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
    let hint_w = hint_width(dc, &lk);
    SelectObject(dc, old);
    ReleaseDC(hwnd, dc);
    let _ = DeleteObject(lk.font);
    let _ = DeleteObject(lk.hint_font);
    size.cx += hint_w;

    let pad = if lk.mirror { 10 } else { 1 };
    let (x, y, h) = match anchor {
        uia::Anchor::Caret(r) => (r.right + 1, r.top, (r.bottom - r.top).max(size.cy)),
        uia::Anchor::Below(r) => {
            // Big fields (whole documents) can end off screen; keep the box visible.
            let screen_h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let h = size.cy + 12;
            (r.left.max(0), (r.bottom + 4).min(screen_h - h - 48), h)
        }
    };
    // A new suggestion fades in over about 75 ms; one you're typing through
    // just updates in place.
    if !VISIBLE.load(Ordering::SeqCst) {
        ALPHA.store(52, Ordering::SeqCst);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 52, LWA_ALPHA);
        SetTimer(hwnd, TIMER_FADE, 15, None);
    }
    let width = size.cx + 2 * pad;
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    // Under the field, the suggestion sits in a small rounded bubble.
    if lk.mirror {
        let rgn = CreateRoundRectRgn(0, 0, width + 1, h + 1, 12, 12);
        let _ = SetWindowRgn(hwnd, rgn, true);
    } else {
        let _ = SetWindowRgn(hwnd, None, true);
    }
    let _ = InvalidateRect(hwnd, None, true);
    VISIBLE.store(true, Ordering::SeqCst);
}

/// The width of the key hint, including the gap before it; 0 when it's off.
unsafe fn hint_width(dc: HDC, lk: &Look) -> i32 {
    if !lk.key_hint {
        return 0;
    }
    let old = SelectObject(dc, lk.hint_font);
    let label: Vec<u16> = word_key_label().encode_utf16().collect();
    let mut sz = SIZE::default();
    let _ = GetTextExtentPoint32W(dc, &label, &mut sz);
    SelectObject(dc, old);
    sz.cx + 10 + 8
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let (text, anchor) = {
        let st = state();
        (st.text.clone(), st.anchor)
    };
    if let Some(anchor) = anchor {
        let lk = look(&anchor);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let bg = if lk.mirror { COLORREF(0x00F9F8F7) } else { lk.bg };
        let brush = CreateSolidBrush(bg);
        FillRect(dc, &rc, brush);
        let _ = DeleteObject(brush);
        if lk.mirror {
            // A hairline edge around the bubble.
            let pen = CreatePen(PS_SOLID, 1, COLORREF(0x00DCD8D6));
            let op = SelectObject(dc, pen);
            let ob = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let _ = RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, 12, 12);
            SelectObject(dc, op);
            SelectObject(dc, ob);
            let _ = DeleteObject(pen);
        }
        let old = SelectObject(dc, lk.font);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, lk.fg);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let pad = if lk.mirror { 10 } else { 1 };
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        let mut trc = RECT { left: rc.left + pad, top: rc.top, right: rc.right, bottom: rc.bottom };
        DrawTextW(dc, &mut wide, &mut trc, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_LEFT);
        // A small rounded "tab" key after the text, so it's clear how to take it.
        if lk.key_hint {
            SelectObject(dc, lk.hint_font);
            let label: Vec<u16> = word_key_label().encode_utf16().collect();
            let mut hs = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &label, &mut hs);
            let left = rc.left + pad + size.cx + 8;
            let mid = (rc.top + rc.bottom) / 2;
            let key = RECT { left, top: mid - hs.cy / 2 - 2, right: left + hs.cx + 10, bottom: mid + hs.cy / 2 + 2 };
            let pen = CreatePen(PS_SOLID, 1, lk.hint);
            let op = SelectObject(dc, pen);
            let ob = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let _ = RoundRect(dc, key.left, key.top, key.right, key.bottom, 7, 7);
            SelectObject(dc, op);
            SelectObject(dc, ob);
            let _ = DeleteObject(pen);
            SetTextColor(dc, lk.hint);
            let mut label = label;
            let mut krc = key;
            DrawTextW(dc, &mut label, &mut krc, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(lk.font);
        let _ = DeleteObject(lk.hint_font);
    }
    let _ = EndPaint(hwnd, &ps);
}

// ------------------------------------------------------------------ tray ---

unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        // Icon 1 is the Ghostwrite icon built into the exe (assets/ghostwrite.rc).
        hIcon: LoadIconW(GetModuleHandleW(None).map(HINSTANCE::from).unwrap_or_default(), PCWSTR(1 as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default(),
        ..Default::default()
    };
    let tip: Vec<u16> = "Ghostwrite: AI autocomplete".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    nid
}

unsafe fn add_tray(hwnd: HWND) {
    let nid = tray_data(hwnd);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

/// Shows a Windows notification from the tray icon.
unsafe fn notify(hwnd: HWND, title: &str, body: &str) {
    let mut nid = tray_data(hwnd);
    nid.uFlags = NIF_INFO;
    let t: Vec<u16> = title.encode_utf16().take(63).collect();
    let b: Vec<u16> = body.encode_utf16().take(255).collect();
    nid.szInfoTitle[..t.len()].copy_from_slice(&t);
    nid.szInfo[..b.len()].copy_from_slice(&b);
    nid.dwInfoFlags = NIIF_INFO;
    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    // Any newer notification replaces the update one, so a click on it no
    // longer means "install". The update notification sets this back after.
    UPDATE_BALLOON.store(false, Ordering::SeqCst);
}

/// Asks the main thread to show a notification, from any thread.
fn notify_later(title: &str, body: &str) {
    *NOTE.lock().unwrap() = Some((title.to_string(), body.to_string()));
    post(WM_APP_NOTE, 0);
}

/// Runs for as long as Ghostwrite does: every few hours, when the setting is
/// on, asks GitHub for the newest build and announces it once.
fn update_watch() {
    use std::time::{Duration, SystemTime};
    let mut next = SystemTime::now() + Duration::from_secs(update::BACKGROUND_FIRST_SECS);
    loop {
        // Short naps against the wall clock, so a PC that slept past the
        // check time looks soon after it wakes.
        std::thread::sleep(Duration::from_secs(30));
        if SystemTime::now() < next {
            continue;
        }
        next = SystemTime::now() + Duration::from_secs(update::BACKGROUND_EVERY_SECS);
        if !cfg().auto_update || UPDATING.load(Ordering::SeqCst) {
            continue;
        }
        match update::check() {
            Ok(Some(rel)) => {
                let notified = update::notified_build();
                let fresh = update::should_notify(rel.build, update::current_build(), notified);
                config::log(&format!(
                    "update check: build {} is out (this is build {}){}",
                    rel.build,
                    update::current_build(),
                    if fresh { "" } else { ", already announced" }
                ));
                *UPDATE_READY.lock().unwrap() = Some(rel.clone());
                if fresh {
                    update::set_notified_build(rel.build);
                    post(WM_APP_UPDATE_READY, 0);
                }
            }
            Ok(None) => config::log(&format!("update check: build {} is the newest", update::current_build())),
            // A quiet failure: the next check is in a few hours anyway.
            Err(e) => config::log(&format!("update check failed: {e}")),
        }
    }
}

/// Downloads and installs the newest build from the tray, without the app
/// window. The new copy replaces this one and reopens Ghostwrite.
fn start_update() {
    if UPDATING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let found = UPDATE_READY.lock().unwrap().clone();
        let rel = match found {
            Some(r) => Ok(Some(r)),
            None => update::check(),
        };
        let res = match rel {
            Ok(Some(rel)) => {
                config::log(&format!("update: downloading build {} from the tray", rel.build));
                notify_later(
                    "Updating Ghostwrite",
                    &format!("Downloading build {}. Ghostwrite reopens by itself when it's done.", rel.build),
                );
                update::download(&rel, |_| {}).and_then(|path| update::install(&path))
            }
            Ok(None) => {
                notify_later("Ghostwrite is up to date", "You already have the newest build.");
                Ok(())
            }
            Err(e) => Err(e),
        };
        if let Err(e) = res {
            config::log(&format!("update from the tray failed: {e}"));
            notify_later("Ghostwrite couldn't update", &format!("{e}. You can try again from the tray menu."));
            UPDATING.store(false, Ordering::SeqCst);
        }
        // On success the new copy closes this one while it installs.
    });
}

unsafe fn remove_tray(hwnd: HWND) {
    let nid = tray_data(hwnd);
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let on = ENABLED.load(Ordering::SeqCst);
    let flags = if on { MF_STRING | MF_CHECKED } else { MF_STRING };
    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open Ghostwrite"));
    let ready = UPDATE_READY.lock().unwrap().clone().filter(|r| r.build > update::current_build());
    let mut update_label: Vec<u16> = Vec::new();
    if let Some(rel) = &ready {
        let busy = UPDATING.load(Ordering::SeqCst);
        let text = if busy { format!("Updating to build {}…", rel.build) } else { format!("Install update (build {})", rel.build) };
        update_label = text.encode_utf16().chain(std::iter::once(0)).collect();
        let f = if busy { MF_STRING | MF_GRAYED } else { MF_STRING };
        let _ = AppendMenuW(menu, f, MENU_UPDATE, PCWSTR(update_label.as_ptr()));
    }
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, flags, MENU_TOGGLE, w!("Suggestions on"));
    // Pause for an hour, or resume, and on or off for the app typed in last.
    let left = PAUSE_UNTIL.load(Ordering::SeqCst).saturating_sub(epoch_ms());
    let pause_text = if left > 0 {
        format!("Resume now (paused, {} min left)", left.div_ceil(60_000))
    } else {
        "Pause for 1 hour".to_string()
    };
    let pause_label: Vec<u16> = pause_text.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = AppendMenuW(menu, if on { MF_STRING } else { MF_STRING | MF_GRAYED }, MENU_PAUSE, PCWSTR(pause_label.as_ptr()));
    let last_app = LAST_APP.lock().unwrap().clone();
    let excluded = cfg().excluded_apps.iter().any(|a| a.eq_ignore_ascii_case(&last_app));
    let mut app_label_w: Vec<u16> = Vec::new();
    if !last_app.is_empty() {
        let t = if excluded { format!("Turn on in {}", app_label(&last_app)) } else { format!("Turn off in {}", app_label(&last_app)) };
        app_label_w = t.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = AppendMenuW(menu, MF_STRING, MENU_THIS_APP, PCWSTR(app_label_w.as_ptr()));
    }
    let quiet: Vec<String> = QUIET_APPS.lock().unwrap().iter().take(5).cloned().collect();
    let quiet_labels: Vec<Vec<u16>> = quiet
        .iter()
        .map(|a| format!("Turn back on in {} (went quiet)", app_label(a)).encode_utf16().chain(std::iter::once(0)).collect())
        .collect();
    for (i, l) in quiet_labels.iter().enumerate() {
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIET_BASE + i, PCWSTR(l.as_ptr()));
    }
    let _ = AppendMenuW(menu, MF_STRING, MENU_CONFIG, w!("Open settings file"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_LOG, w!("Open log file"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    drop(update_label);
    drop(pause_label);
    drop(app_label_w);
    drop(quiet_labels);
    let picked = cmd.0 as usize;
    if (MENU_QUIET_BASE..MENU_QUIET_BASE + quiet.len()).contains(&picked) {
        let app = &quiet[picked - MENU_QUIET_BASE];
        QUIET_APPS.lock().unwrap().retain(|a| a != app);
        count_taken(app);
        config::log(&format!("suggestions back on in {app}"));
        return;
    }
    match picked {
        MENU_OPEN => system::open_settings(),
        MENU_UPDATE => start_update(),
        MENU_PAUSE => {
            if left > 0 {
                PAUSE_UNTIL.store(0, Ordering::SeqCst);
                config::log("resumed from the tray");
            } else {
                PAUSE_UNTIL.store(epoch_ms() + PAUSE_MS, Ordering::SeqCst);
                hide();
                config::log("paused for an hour from the tray");
            }
        }
        MENU_THIS_APP => {
            if let Some(c) = CFG.get() {
                let mut c = c.write().unwrap();
                if excluded {
                    c.excluded_apps.retain(|a| !a.eq_ignore_ascii_case(&last_app));
                } else {
                    c.excluded_apps.push(last_app.to_lowercase());
                    hide();
                }
                config::save(&c);
            }
            CFG_VERSION.fetch_add(1, Ordering::SeqCst);
            config::log(&format!("{} {} from the tray", if excluded { "turned on in" } else { "turned off in" }, last_app));
        }
        MENU_TOGGLE => {
            ENABLED.store(!on, Ordering::SeqCst);
            hide();
            if let Some(c) = CFG.get() {
                let mut c = c.write().unwrap();
                c.enabled = !on;
                config::save(&c);
            }
        }
        MENU_CONFIG => system::open_in_notepad(&config::config_path()),
        MENU_LOG => system::open_in_notepad(&config::log_path()),
        MENU_QUIT => {
            // Quit means everything: hide the tray icon at once, close any open
            // Ghostwrite window, free the model's memory in Ollama, then exit.
            hide();
            remove_tray(hwnd);
            install::close_other_copies();
            llm::Llm::new(cfg()).unload();
            config::log("quit from the tray");
            let _ = DestroyWindow(hwnd);
        }
        _ => {}
    }
}

