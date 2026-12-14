//! Pure text helpers, kept free of Windows calls so they can be tested anywhere.

/// If the user typed (or accepted) the start of the last suggestion, the rest still stands.
pub fn reuse(last_ctx: &str, last_sugg: &str, now: &str) -> Option<String> {
    if last_ctx.is_empty() || last_sugg.is_empty() {
        return None;
    }
    // The context window slides as the field grows, so line the two up on the
    // tail of the old context instead of its start.
    let key_start = last_ctx
        .char_indices()
        .rev()
        .nth(199)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let key = &last_ctx[key_start..];
    let pos = now.rfind(key)?;
    let typed = &now[pos + key.len()..];
    if typed.len() > last_sugg.len() {
        return None;
    }
    if typed.is_empty() {
        return Some(last_sugg.to_string());
    }
    let rest = last_sugg.strip_prefix(typed)?;
    if rest.trim().is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Turns raw model output into a short, single-line suggestion.
pub fn clean(before: &str, raw: &str, max_words: usize) -> Option<String> {
    let line = raw.split(['\n', '\r']).next().unwrap_or("");
    let mut s = line.to_string();

    // Don't double up a space the user already typed.
    if before.ends_with(char::is_whitespace) {
        s = s.trim_start().to_string();
    }

    // Keep at most `max_words` words, counting the leading partial word.
    let mut out = String::new();
    let mut words = 0;
    let mut in_word = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if in_word {
                words += 1;
                in_word = false;
                if words >= max_words {
                    break;
                }
            }
        } else {
            in_word = true;
        }
        out.push(ch);
    }
    let out = out.trim_end().to_string();
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Splits off the next word to accept: leading spaces, then the word itself.
/// Returns (to_insert, remaining).
pub fn next_word(s: &str) -> (String, String) {
    let mut idx = 0;
    let mut seen_word = false;
    for (i, ch) in s.char_indices() {
        if ch.is_whitespace() {
            if seen_word {
                idx = i;
                return (s[..idx].to_string(), s[idx..].to_string());
            }
        } else {
            seen_word = true;
        }
        idx = i + ch.len_utf8();
    }
    (s[..idx].to_string(), s[idx..].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_when_typing_along() {
        assert_eq!(reuse("Hi ", "there friend", "Hi th").as_deref(), Some("ere friend"));
        assert_eq!(reuse("Hi ", "there friend", "Hi there").as_deref(), Some(" friend"));
        assert_eq!(reuse("Hi ", "there friend", "Hi x"), None);
        assert_eq!(reuse("Hi ", "there", "Hi there"), None);
    }

    #[test]
    fn reuse_with_sliding_window() {
        let old: String = "x".repeat(300) + "Dear team, ";
        // The new read starts 50 chars later but ends with the typed text.
        let now: String = "x".repeat(250) + "Dear team, I wa";
        assert_eq!(reuse(&old, "I want to thank you", &now).as_deref(), Some("nt to thank you"));
    }

    #[test]
    fn trims_space_after_space() {
        assert_eq!(clean("Hello ", " world, how", 8).unwrap(), "world, how");
    }

    #[test]
    fn caps_words() {
        assert_eq!(clean("I ", "one two three four", 2).unwrap(), "one two");
    }

    #[test]
    fn mid_word_completion_is_kept() {
        assert_eq!(clean("Thank", "s for the update", 8).unwrap(), "s for the update");
    }

    #[test]
    fn stops_at_newline() {
        assert_eq!(clean("a ", "b c\nd e", 8).unwrap(), "b c");
        assert!(clean("a ", "\nd e", 8).is_none());
    }

    #[test]
    fn next_word_splits() {
        assert_eq!(next_word(" world again"), (" world".into(), " again".into()));
        assert_eq!(next_word("s for"), ("s".into(), " for".into()));
        assert_eq!(next_word("end"), ("end".into(), "".into()));
    }
}
