//! Talks to a local Ollama server. The text before the caret is sent as a raw
//! prompt so the model simply continues it, which is what autocomplete needs.

use crate::config::Config;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

/// How long Ollama keeps the model in memory after the last suggestion.
const KEEP_ALIVE: &str = "24h";

/// The model's working memory, in tokens. A suggestion prompt is a few
/// hundred tokens, so a small window loads faster and uses less memory.
const NUM_CTX: u32 = 2048;

/// Requests in a row that got no answer in time.
static TIMEOUTS: AtomicU32 = AtomicU32::new(0);
/// True while the model is being reloaded after Ollama stopped answering.
static RECOVERING: AtomicBool = AtomicBool::new(false);
/// After Ollama answers with an error, nothing more is sent until this time
/// (ms since 1970), so a broken model isn't asked again on every key press.
static PAUSED_UNTIL: AtomicU64 = AtomicU64::new(0);
const ERROR_PAUSE_MS: u64 = 10_000;

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Ollama's own reason from an error reply, like "model requires more system memory".
fn ollama_reason(resp: ureq::Response) -> String {
    let body = resp.into_string().unwrap_or_default();
    serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.trim().chars().take(300).collect())
}

pub struct Llm {
    agent: ureq::Agent,
    cfg: Config,
}

impl Llm {
    pub fn new(cfg: Config) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(cfg.request_timeout_ms))
            .build();
        Llm { agent, cfg }
    }

    /// Loads the model into memory so the first real suggestion is fast.
    /// Loading can take a while on a PC without a graphics card, and Ollama
    /// may still be starting at sign-in, so this waits patiently.
    /// Asks Ollama to drop the model from memory now, instead of keeping it
    /// loaded for hours. Used when Ghostwrite quits.
    pub fn unload(&self) {
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build();
        let _ = agent.post(&url).send_json(json!({ "model": self.cfg.model, "keep_alive": 0 }));
    }

    pub fn warm_up(&self) {
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(300)).build();
        let started = std::time::Instant::now();
        for attempt in 0..60 {
            // An empty prompt just loads the model (Ollama's documented way),
            // with the same window size the suggestions use, so the first one
            // doesn't load it again.
            let body = json!({ "model": self.cfg.model, "keep_alive": KEEP_ALIVE, "options": { "num_ctx": NUM_CTX } });
            match agent.post(&url).send_json(body) {
                Ok(_) => {
                    crate::config::log(&format!(
                        "model {} is loaded ({} s)",
                        self.cfg.model,
                        started.elapsed().as_secs()
                    ));
                    return;
                }
                Err(ureq::Error::Status(404, _)) => {
                    crate::config::log(&format!(
                        "model {} isn't downloaded in Ollama. Open Ghostwrite > Model to download it.",
                        self.cfg.model
                    ));
                    return;
                }
                Err(ureq::Error::Status(code, resp)) => {
                    if attempt == 0 {
                        crate::config::log(&format!(
                            "Ollama couldn't load {} (error {code}): {}. Quitting Ollama from the tray and opening it again often fixes this.",
                            self.cfg.model,
                            ollama_reason(resp)
                        ));
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
                Err(e) => {
                    if attempt == 0 {
                        crate::config::log(&format!("waiting for Ollama at {} ({e})", self.cfg.ollama_url));
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
            }
        }
        crate::config::log("Ollama never answered. Is it installed and running?");
    }

    /// A suggestion for the text before the caret, typed in `app_exe` under `window_title`.
    pub fn complete(&self, before_caret: &str, app_exe: &str, window_title: &str, examples: &[String]) -> Option<String> {
        let app_note = self.cfg.note_for(app_exe);
        let about = self.about_with_spelling();
        let extras = crate::text::Extras { about_you: &about, app_note: &app_note, examples };
        let prompt = crate::text::build_prompt(app_exe, window_title, before_caret, self.cfg.app_context, &extras);
        let raw = self.generate(&prompt)?;
        let cleaned = crate::text::clean(before_caret, &raw, self.cfg.max_words)?;
        let polished = crate::text::polish(before_caret, &cleaned);
        if polished.is_none() {
            crate::config::log("suggestion dropped: it didn't read as a sensible continuation");
        }
        polished
    }

    /// What the person wrote about themselves, plus the spelling they picked.
    fn about_with_spelling(&self) -> String {
        let mut about = self.cfg.about_you.trim().to_string();
        let spelling = match self.cfg.spelling.as_str() {
            "en-GB" => "Writes in British English.",
            "en-US" => "Writes in American English.",
            _ => "",
        };
        if !spelling.is_empty() {
            if !about.is_empty() {
                about.push(' ');
            }
            about.push_str(spelling);
        }
        about
    }

    /// A clearer version of `text`, keeping its meaning and the writer's voice.
    /// Base models follow examples better than orders, so the prompt shows two.
    pub fn rewrite(&self, text: &str) -> Option<String> {
        let english = match self.cfg.spelling.as_str() {
            "en-GB" => " in British English",
            "en-US" => " in American English",
            _ => "",
        };
        let src = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let prompt = format!(
            "Each message is rewritten{english} to read clearly and correctly, keeping its meaning, length and tone.\n\n\
             Original: i cant make it tomorow, can we do friday insted\n\
             Rewritten: I can't make it tomorrow. Can we do Friday instead?\n\n\
             Original: thanks for sending the files i will look at them and get back to you soon as possible\n\
             Rewritten: Thanks for sending the files. I'll look at them and get back to you as soon as possible.\n\n\
             Original: {src}\n\
             Rewritten:"
        );
        let words = src.split_whitespace().count();
        let raw = self.generate_opts(&prompt, (words as u32 * 3).clamp(16, 160), words * 2 + 6)?;
        let line = raw.split(['\n', '\r']).next().unwrap_or("").trim().to_string();
        if line.is_empty() || line.eq_ignore_ascii_case(&src) {
            return None;
        }
        Some(line)
    }

    /// An opening line for a reply, from the conversation visible in the window.
    pub fn reply(&self, conversation: &str, app_exe: &str) -> Option<String> {
        let app = crate::text::friendly_app_name(app_exe);
        let place = if app.is_empty() { String::new() } else { format!(" in {app}") };
        let about = self.about_with_spelling();
        let mut prompt = String::new();
        if !about.is_empty() {
            prompt.push_str(&format!("About the writer: {about}\n\n"));
        }
        prompt.push_str(&format!("A conversation{place}. The latest messages:\n{}\n\nThe writer's reply:", conversation.trim()));
        let raw = self.generate_opts(&prompt, 32, 18)?;
        let line = raw.split(['\n', '\r']).next().unwrap_or("").trim().trim_matches('"').trim().to_string();
        if line.is_empty() {
            None
        } else {
            Some(line)
        }
    }

    fn generate(&self, prompt: &str) -> Option<String> {
        self.generate_opts(prompt, self.cfg.max_tokens, self.cfg.max_words)
    }

    /// Streams the model's answer and stops as soon as there is enough for a
    /// suggestion (a line break, or one word more than `max_words`). Closing the
    /// stream early tells Ollama to stop, which keeps slow PCs responsive.
    fn generate_opts(&self, prompt: &str, num_predict: u32, max_words: usize) -> Option<String> {
        use std::io::BufRead;
        if RECOVERING.load(Ordering::SeqCst) || epoch_ms() < PAUSED_UNTIL.load(Ordering::SeqCst) {
            return None;
        }
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let started = std::time::Instant::now();
        let body = json!({
            "model": self.cfg.model,
            "prompt": prompt,
            "raw": true,
            "stream": true,
            "keep_alive": KEEP_ALIVE,
            "options": {
                "num_predict": num_predict,
                "num_ctx": NUM_CTX,
                "temperature": self.cfg.temperature,
                "top_p": 0.9,
                "top_k": 20,
                "repeat_penalty": 1.15,
                "stop": ["\n", "\r"]
            }
        });
        let resp = match self.agent.post(&url).send_json(body) {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => {
                crate::config::log(&format!(
                    "model {} isn't downloaded in Ollama. Open Ghostwrite > Model to download it.",
                    self.cfg.model
                ));
                return None;
            }
            Err(ureq::Error::Status(code, resp)) => {
                crate::config::log(&format!(
                    "Ollama couldn't answer with {} (error {code}): {}. Ghostwrite waits 10 s before asking again. Quitting Ollama from the tray and opening it again often fixes this.",
                    self.cfg.model,
                    ollama_reason(resp)
                ));
                PAUSED_UNTIL.store(epoch_ms() + ERROR_PAUSE_MS, Ordering::SeqCst);
                return None;
            }
            Err(e) => {
                self.log_failure(started, &e.to_string());
                return None;
            }
        };
        let mut out = String::new();
        let mut first_token_ms = None;
        let reader = std::io::BufReader::new(resp.into_reader());
        for line in reader.lines() {
            let line = match line {
                Ok(l) => l,
                Err(e) => {
                    if out.is_empty() {
                        self.log_failure(started, &e.to_string());
                        return None;
                    }
                    break;
                }
            };
            let v: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if let Some(piece) = v["response"].as_str() {
                if first_token_ms.is_none() && !piece.is_empty() {
                    first_token_ms = Some(started.elapsed().as_millis());
                }
                out.push_str(piece);
            }
            let enough = out.contains('\n') || out.split_whitespace().count() > max_words;
            if enough || v["done"].as_bool() == Some(true) {
                break;
            }
        }
        TIMEOUTS.store(0, Ordering::SeqCst);
        crate::config::log(&format!(
            "model answered: first word after {} ms, done after {} ms",
            first_token_ms.unwrap_or(0),
            started.elapsed().as_millis()
        ));
        Some(out)
    }

    fn log_failure(&self, started: std::time::Instant, err: &str) {
        if started.elapsed().as_millis() as u64 + 200 >= self.cfg.request_timeout_ms {
            crate::config::log(&format!(
                "Ollama took longer than {} s to answer. If this keeps happening, choose the smaller qwen2.5:0.5b in Ghostwrite > Model.",
                self.cfg.request_timeout_ms / 1000
            ));
            // Ollama can get stuck behind a slow or abandoned request and then
            // never answer again until the model is loaded afresh. After two
            // timeouts in a row, unload and reload the model, and send nothing
            // more until it's back.
            if TIMEOUTS.fetch_add(1, Ordering::SeqCst) + 1 >= 2 && !RECOVERING.swap(true, Ordering::SeqCst) {
                let cfg = self.cfg.clone();
                std::thread::spawn(move || {
                    crate::config::log("Ollama stopped answering, so the model is being reloaded");
                    let llm = Llm::new(cfg);
                    llm.unload();
                    std::thread::sleep(Duration::from_millis(500));
                    llm.warm_up();
                    TIMEOUTS.store(0, Ordering::SeqCst);
                    RECOVERING.store(false, Ordering::SeqCst);
                });
            }
        } else {
            crate::config::log(&format!("ollama request failed: {err}"));
        }
    }
}

