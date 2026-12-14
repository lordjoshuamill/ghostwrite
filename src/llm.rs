//! Talks to a local Ollama server. The text before the caret is sent as a raw
//! prompt so the model simply continues it, which is what autocomplete needs.

use crate::config::Config;
use serde_json::json;
use std::time::Duration;

/// How long Ollama keeps the model in memory after the last suggestion.
const KEEP_ALIVE: &str = "24h";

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
    pub fn warm_up(&self) {
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(300)).build();
        let started = std::time::Instant::now();
        for attempt in 0..60 {
            // An empty prompt just loads the model (Ollama's documented way).
            let body = json!({ "model": self.cfg.model, "keep_alive": KEEP_ALIVE });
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

    pub fn complete(&self, before_caret: &str) -> Option<String> {
        let raw = self.generate(before_caret)?;
        crate::text::clean(before_caret, &raw, self.cfg.max_words)
    }

    fn generate(&self, prompt: &str) -> Option<String> {
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let started = std::time::Instant::now();
        let body = json!({
            "model": self.cfg.model,
            "prompt": prompt,
            "raw": true,
            "stream": false,
            "keep_alive": KEEP_ALIVE,
            "options": {
                "num_predict": self.cfg.max_tokens,
                "temperature": self.cfg.temperature,
                "top_p": 0.9,
                "stop": ["\n", "\r"]
            }
        });
        match self.agent.post(&url).send_json(body) {
            Ok(resp) => {
                let v: serde_json::Value = resp.into_json().ok()?;
                v.get("response")?.as_str().map(|s| s.to_string())
            }
            Err(ureq::Error::Status(404, _)) => {
                crate::config::log(&format!(
                    "model {} isn't downloaded in Ollama. Open Ghostwrite > Model to download it.",
                    self.cfg.model
                ));
                None
            }
            Err(ureq::Error::Transport(e)) if started.elapsed().as_millis() as u64 + 200 >= self.cfg.request_timeout_ms => {
                crate::config::log(&format!(
                    "Ollama took longer than {} s to answer ({e}). It may still be loading the model; if this keeps happening, choose a smaller model (qwen2.5:0.5b) in Ghostwrite > Model.",
                    self.cfg.request_timeout_ms / 1000
                ));
                None
            }
            Err(e) => {
                crate::config::log(&format!("ollama request failed: {e}"));
                None
            }
        }
    }
}

