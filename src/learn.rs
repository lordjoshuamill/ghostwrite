//! Learning from your own writing (opt-in), the part with no Windows calls so it
//! can be tested anywhere. `memory.rs` stores what this keeps, encrypted.
//!
//! It keeps whole sentences you have finished typing, after removing anything that
//! looks private, and later shows the model a few that resemble what you're writing
//! now, so suggestions pick up your names, phrases and tone.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most sentences kept; the oldest go first.
pub const MAX_SNIPPETS: usize = 400;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Snippet {
    pub text: String,
    /// Process the sentence was typed in, e.g. "outlook.exe".
    pub app: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub snippets: Vec<Snippet>,
}

impl Memory {
    /// Adds the finished sentences in `before` (text up to the caret). Returns how many were new.
    pub fn observe(&mut self, before: &str, app: &str) -> usize {
        let mut added = 0;
        for s in finished_sentences(before) {
            if !is_safe_to_keep(&s) {
                continue;
            }
            if self.snippets.iter().any(|x| x.text == s) {
                continue;
            }
            self.snippets.push(Snippet { text: s, app: app.to_string() });
            added += 1;
        }
        if self.snippets.len() > MAX_SNIPPETS {
            let extra = self.snippets.len() - MAX_SNIPPETS;
            self.snippets.drain(..extra);
        }
        added
    }

    /// Up to `n` past sentences most like what is being written now, best first.
    /// Sentences already in the current text are skipped (the model sees those anyway).
    pub fn relevant(&self, before: &str, app: &str, n: usize) -> Vec<String> {
        let now = words(&tail(before, 200));
        if now.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(f32, usize)> = self
            .snippets
            .iter()
            .enumerate()
            .filter(|(_, s)| !before.contains(&s.text))
            .map(|(i, s)| {
                let w = words(&s.text);
                let common = w.intersection(&now).count() as f32;
                let mut score = common / ((w.len() + 1) as f32).sqrt();
                if s.app == app {
                    score += 0.5;
                }
                // Slight preference for recent sentences.
                score += i as f32 / (self.snippets.len() as f32 * 10.0);
                (score, i)
            })
            .filter(|(score, _)| *score > 0.6)
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        scored.into_iter().take(n).map(|(_, i)| self.snippets[i].text.clone()).collect()
    }
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

/// Lower-case content words of 3+ letters.
fn words(s: &str) -> HashSet<String> {
    const STOP: [&str; 24] = [
        "the", "and", "for", "you", "that", "this", "with", "are", "was", "have", "but", "not",
        "your", "from", "will", "can", "all", "has", "our", "they", "just", "what", "about", "would",
    ];
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(|w| w.to_lowercase())
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

/// Sentences that end with . ! or ? followed by more text (so the last, unfinished
/// one is never kept), 5 to 40 words long.
pub fn finished_sentences(before: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = before.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let is_end = ".!?".contains(c)
            && chars.get(k + 1).map(|&(_, n)| n.is_whitespace()).unwrap_or(false);
        let is_break = c == '\n';
        if is_end || is_break {
            let end = if is_end { i + c.len_utf8() } else { i };
            let s = before[start..end].trim();
            let n = s.split_whitespace().count();
            if (5..=40).contains(&n) && s.len() <= 300 {
                out.push(s.to_string());
            }
            start = i + c.len_utf8();
        }
    }
    out
}

/// Refuses anything that may be private: long digit runs (card, phone, account,
/// ID numbers), email addresses, links, long unbroken tokens (keys, codes) and
/// sentences that mention passwords or codes.
pub fn is_safe_to_keep(s: &str) -> bool {
    let lower = s.to_lowercase();
    for bad in [
        "password", "passcode", "pin ", "pin:", "otp", "one-time", "verification code", "cvv",
        "account number", "routing", "iban", "swift", "ssn", "nrc", "passport", "secret", "api key",
        "token", "http", "www.", "@",
    ] {
        if lower.contains(bad) {
            return false;
        }
    }
    let mut run = 0;
    for c in s.chars() {
        if c.is_ascii_digit() {
            run += 1;
            if run >= 5 {
                return false;
            }
        } else if c != ' ' && c != '-' {
            run = 0;
        }
    }
    if s.split_whitespace().any(|w| w.chars().count() >= 24) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_finished_sentences() {
        let t = "Thanks for the update on the fleet trackers. We will install them on Monday morning. And then we";
        assert_eq!(
            finished_sentences(t),
            vec![
                "Thanks for the update on the fleet trackers.".to_string(),
                "We will install them on Monday morning.".to_string()
            ]
        );
    }

    #[test]
    fn refuses_private_looking_text() {
        assert!(!is_safe_to_keep("My card is 4111 1111 1111 1111 thanks."));
        assert!(!is_safe_to_keep("The password for the router is below."));
        assert!(!is_safe_to_keep("Email me at someone@example.com please."));
        assert!(!is_safe_to_keep("Use key sk_live_abcdefghijklmnopqrstuvwxyz now."));
        assert!(is_safe_to_keep("We will install the trackers on Monday morning."));
        assert!(is_safe_to_keep("Meeting at 10 on the 3rd floor."));
    }

    #[test]
    fn picks_relevant_and_dedupes() {
        let mut m = Memory::default();
        assert_eq!(m.observe("Thanks for the update on the fleet trackers. Next", "outlook.exe"), 1);
        assert_eq!(m.observe("Thanks for the update on the fleet trackers. Next", "outlook.exe"), 0);
        m.observe("The biennale opening needs more volunteers this year. Ok", "slack.exe");
        let r = m.relevant("Quick note about the fleet trackers", "outlook.exe", 2);
        assert_eq!(r, vec!["Thanks for the update on the fleet trackers.".to_string()]);
        assert!(m.relevant("hello there", "x.exe", 2).is_empty());
    }

    #[test]
    fn caps_size() {
        let mut m = Memory::default();
        for i in 0..(MAX_SNIPPETS + 10) {
            m.observe(&format!("This is sentence number {} in the test. x", "word".repeat(i % 7 + 1) + &"a".repeat(i % 13)), "a.exe");
        }
        assert!(m.snippets.len() <= MAX_SNIPPETS);
    }
}
