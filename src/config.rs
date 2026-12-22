//! Settings, stored as JSON in %APPDATA%\Ghostwrite\config.json.
//! A default file is written on first run so it can be edited by hand.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Master switch, also set from the tray menu and the app window.
    pub enabled: bool,
    /// Base URL of the local Ollama server.
    pub ollama_url: String,
    /// Any Ollama model tag. Small models keep latency low.
    pub model: String,
    /// Milliseconds of no typing before a suggestion is requested.
    pub debounce_ms: u32,
    /// How many characters before the caret are sent to the model.
    pub context_chars: i32,
    /// No suggestion until the field holds at least this many characters.
    pub min_context_chars: usize,
    /// Longest suggestion shown, in words.
    pub max_words: usize,
    /// Tokens the model may generate per request.
    pub max_tokens: u32,
    pub temperature: f32,
    /// Give up on a model request after this many milliseconds.
    pub request_timeout_ms: u64,
    /// Lower-case process names (e.g. "keepass.exe") where suggestions never appear.
    pub excluded_apps: Vec<String>,
    /// Tell the model which app and window the text is in.
    pub app_context: bool,
    /// Learn from sentences you finish typing (kept encrypted on this PC). Off unless you turn it on.
    pub learning: bool,
    /// "system" (follow Windows), "light" or "dark".
    pub appearance: String,
    /// Fix typos when you finish a word (space, full stop or comma).
    pub autocorrect: bool,
    /// A few sentences about you, given with every suggestion.
    pub about_you: String,
    /// Notes for single apps, keyed by program name ("whatsapp.exe").
    pub app_notes: std::collections::BTreeMap<String, String>,
    /// Font used to draw suggestions.
    pub font: String,
    /// Show a small "Tab" key after the suggestion.
    pub key_hint: bool,
    /// How many words each Tab press takes (1, 2 or 3).
    pub tab_words: usize,
    /// The welcome walkthrough has been finished or skipped.
    pub onboarded: bool,
    /// Look for a new build every few hours from the tray and say so with a
    /// Windows notification.
    pub auto_update: bool,
    /// Key that takes the next word(s): "tab", "right" or "backtick".
    pub key_take_word: String,
    /// Key that takes the whole suggestion: "backtick", "shift_tab" or "end".
    pub key_take_all: String,
    /// Asks for a suggestion right away (and a reply starter in an empty box):
    /// "ctrl_backtick", "ctrl_space" or "alt_slash".
    pub key_suggest_now: String,
    /// Rewrites the selected text, or the sentence before the caret:
    /// "ctrl_shift_space", "alt_shift_r" or "off".
    pub key_rewrite: String,
    /// After you take a whole suggestion, the next one comes straight away.
    pub chain: bool,
    /// Stop suggesting in an app where the last suggestions were all skipped.
    pub quiet_when_ignored: bool,
    /// :fire: and a space becomes 🔥.
    pub emoji: bool,
    /// Suggest now in an empty chat box drafts an opening line for a reply.
    pub reply_starter: bool,
    /// Spelling for typo fixes and suggestions: "system", "en-GB" or "en-US".
    pub spelling: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            ollama_url: "http://127.0.0.1:11434".into(),
            model: "qwen2.5:0.5b-base".into(),
            debounce_ms: 100,
            context_chars: 600,
            min_context_chars: 10,
            max_words: 8,
            max_tokens: 12,
            temperature: 0.1,
            request_timeout_ms: 12000,
            excluded_apps: vec![
                "keepass.exe".into(),
                "keepassxc.exe".into(),
                "1password.exe".into(),
                "bitwarden.exe".into(),
                "windowsterminal.exe".into(),
                "cmd.exe".into(),
                "powershell.exe".into(),
                "mstsc.exe".into(),
                "ghostwrite.exe".into(),
            ],
            app_context: true,
            learning: false,
            autocorrect: true,
            appearance: "system".into(),
            about_you: String::new(),
            app_notes: Default::default(),
            font: "Segoe UI".into(),
            key_hint: true,
            tab_words: 1,
            onboarded: false,
            auto_update: true,
            key_take_word: "tab".into(),
            key_take_all: "backtick".into(),
            key_suggest_now: "ctrl_backtick".into(),
            key_rewrite: "ctrl_shift_space".into(),
            chain: true,
            quiet_when_ignored: true,
            emoji: true,
            reply_starter: true,
            spelling: "system".into(),
        }
    }
}

impl Config {
    /// The note for one app, matched by program name without caring about case.
    pub fn note_for(&self, app_exe: &str) -> String {
        self.app_notes
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(app_exe))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Ghostwrite").join("config.json")
}

pub fn exists() -> bool {
    config_path().exists()
}

pub fn save(cfg: &Config) {
    let path = config_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, serde_json::to_string_pretty(cfg).unwrap());
}

/// Words accepted, for the app window.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// Days since 1970 (UTC) that `today` counts.
    pub day: u64,
    pub today: u64,
    pub total: u64,
}

fn stats_path() -> PathBuf {
    config_path().with_file_name("stats.json")
}

fn today() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0)
}

pub fn load_stats() -> Stats {
    let mut s: Stats = std::fs::read_to_string(stats_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if s.day != today() {
        s.day = today();
        s.today = 0;
    }
    s
}

pub fn add_words(n: u64) {
    let mut s = load_stats();
    s.today += n;
    s.total += n;
    let _ = std::fs::write(stats_path(), serde_json::to_string(&s).unwrap());
}

/// Settings saved by older versions may carry values that turned out too tight.
fn migrate(mut c: Config) -> Config {
    if c.request_timeout_ms <= 4000 {
        c.request_timeout_ms = 12000;
    }
    // Shorter context and answers: much faster on PCs without a graphics card.
    if c.context_chars == 1500 {
        c.context_chars = 600;
    }
    if c.max_tokens == 20 {
        c.max_tokens = 12;
    }
    // Lower randomness and a little more text before suggesting.
    if (c.temperature - 0.2).abs() < 1e-6 {
        c.temperature = 0.1;
    }
    if c.min_context_chars == 6 {
        c.min_context_chars = 10;
    }
    // Suggestions keep up as you type now, so the pause before one can be shorter.
    if c.debounce_ms == 180 {
        c.debounce_ms = 100;
    }
    c.tab_words = c.tab_words.clamp(1, 3);
    // One key can't do two jobs: if both pick the key above Tab, the whole
    // suggestion moves to Shift + Tab.
    if c.key_take_word == c.key_take_all {
        c.key_take_all = if c.key_take_word == "backtick" { "shift_tab".into() } else { "backtick".into() };
    }
    c
}

pub fn load() -> Config {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        // Windows tools often save UTF-8 with a byte-order mark; ignore it.
        Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}'))
            .map(migrate)
            .unwrap_or_else(|e| {
                log(&format!("config.json could not be parsed ({e}); using defaults"));
                Config::default()
            }),
        Err(_) => {
            let cfg = Config::default();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap());
            cfg
        }
    }
}

pub fn log_path() -> PathBuf {
    config_path().with_file_name("ghostwrite.log")
}

/// The previous log file, kept when the current one grows past 1 MB.
pub fn old_log_path() -> PathBuf {
    config_path().with_file_name("ghostwrite.old.log")
}

/// The last line logged and how many times it came again since.
static LAST_LINE: std::sync::Mutex<Option<(String, u32)>> = std::sync::Mutex::new(None);

/// Today's date and the time on this PC, like "2026-12-22 01:44:23".
pub fn stamp() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{:02}:{:02}:{:02} UTC", (secs / 3600) % 24, (secs / 60) % 60, secs % 60)
    }
}

fn write_line(line: &str) {
    use std::io::Write;
    let path = log_path();
    // Keep the file small: past 1 MB it becomes ghostwrite.old.log and a new one starts.
    if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::remove_file(old_log_path());
        let _ = std::fs::rename(&path, old_log_path());
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// Appends a dated line to %APPDATA%\Ghostwrite\ghostwrite.log.
/// Only says what happened and why; never logs typed text. The same line
/// coming again and again is written once, with a count after it.
pub fn log(msg: &str) {
    let mut last = LAST_LINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((prev, n)) = last.as_mut() {
        if prev == msg {
            *n += 1;
            if *n >= 100 {
                write_line(&format!("{}  ...the same again {} times", stamp(), *n));
                *n = 0;
            }
            return;
        }
        if *n > 0 {
            write_line(&format!("{}  ...the same again {} times", stamp(), *n));
        }
    }
    *last = Some((msg.to_string(), 0));
    write_line(&format!("{}  {msg}", stamp()));
}

/// The newest `lines` lines of the log, oldest first.
pub fn recent_log(lines: usize) -> String {
    let text = std::fs::read_to_string(log_path()).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\r\n")
}

/// Empties the log, keeping nothing.
pub fn clear_log() {
    *LAST_LINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_file(old_log_path());
    let _ = std::fs::write(log_path(), "");
    log("log cleared");
}
