//! Talks to a local Ollama server. The text before the caret is sent as a raw
//! prompt so the model simply continues it, which is what autocomplete needs.

use crate::config::Config;
use serde_json::json;
use std::time::Duration;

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
    pub fn warm_up(&self) {
        match self.generate("Hello") {
            Some(_) => crate::config::log(&format!("model {} is loaded and answering", self.cfg.model)),
            None => crate::config::log(&format!(
                "model {} did not answer at {}. Is Ollama running, and was the model pulled?",
                self.cfg.model, self.cfg.ollama_url
            )),
        }
    }

    pub fn complete(&self, before_caret: &str) -> Option<String> {
        let raw = self.generate(before_caret)?;
        crate::text::clean(before_caret, &raw, self.cfg.max_words)
    }

    fn generate(&self, prompt: &str) -> Option<String> {
        let url = format!("{}/api/generate", self.cfg.ollama_url.trim_end_matches('/'));
        let body = json!({
            "model": self.cfg.model,
            "prompt": prompt,
            "raw": true,
            "stream": false,
            "keep_alive": "30m",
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
            Err(e) => {
                crate::config::log(&format!("ollama request failed: {e}"));
                None
            }
        }
    }
}

