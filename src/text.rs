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

/// Splits off the next `n` words (at least one), the way pressing Tab `n`
/// times would. Returns (to_insert, remaining).
pub fn next_words(s: &str, n: usize) -> (String, String) {
    let mut insert = String::new();
    let mut rest = s.to_string();
    for _ in 0..n.max(1) {
        if rest.trim().is_empty() {
            break;
        }
        let (w, r) = next_word(&rest);
        insert.push_str(&w);
        rest = r;
    }
    (insert, rest)
}

/// Extra things placed before the typed text: a note the person wrote about
/// themselves, a note for this app, and sentences learning kept.
#[derive(Default)]
pub struct Extras<'a> {
    pub about_you: &'a str,
    pub app_note: &'a str,
    pub examples: &'a [String],
}

/// Builds what the model continues. Base models continue documents, so a short
/// line saying where the text is being typed steers them toward the right kind of
/// writing (an email, a chat message, notes) without asking them anything. The
/// notes and earlier sentences go first, written as plain facts about the writer,
/// because a base model reads them as context rather than as orders.
pub fn build_prompt(app_exe: &str, window_title: &str, before: &str, with_context: bool, extras: &Extras) -> String {
    let main = build_prompt_inner(app_exe, window_title, before, with_context);
    let mut p = String::new();
    let about = one_line(extras.about_you, 400);
    if !about.is_empty() {
        p.push_str("About the writer: ");
        p.push_str(&about);
        p.push('\n');
    }
    let note = one_line(extras.app_note, 300);
    if !note.is_empty() {
        let app = friendly_app_name(app_exe);
        if app.is_empty() {
            p.push_str("Note: ");
        } else {
            p.push_str(&format!("When writing in {app}: "));
        }
        p.push_str(&note);
        p.push('\n');
    }
    if !extras.examples.is_empty() {
        if !p.is_empty() {
            p.push('\n');
        }
        p.push_str("Some sentences this person wrote earlier:\n");
        for e in extras.examples {
            p.push_str("- ");
            p.push_str(e);
            p.push('\n');
        }
    }
    if p.is_empty() {
        return main;
    }
    p.push('\n');
    p.push_str(&main);
    p
}

/// Joins lines with spaces and caps the length, so a long note can't crowd out
/// the text being typed.
fn one_line(s: &str, max_chars: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(max_chars).collect()
}

fn build_prompt_inner(app_exe: &str, window_title: &str, before: &str, with_context: bool) -> String {
    if !with_context {
        return before.to_string();
    }
    let app = friendly_app_name(app_exe);
    let title: String = window_title.chars().take(120).collect();
    let header = match (app.is_empty(), title.trim().is_empty()) {
        (true, true) => return before.to_string(),
        (false, true) => format!("Text typed in {app}:"),
        (true, false) => format!("Text typed in \"{}\":", title.trim()),
        (false, false) => format!("Text typed in {app} (\"{}\"):", title.trim()),
    };
    format!("{header}\n\n{before}")
}

/// "chrome.exe" -> "Chrome", "winword.exe" -> "Word".
pub fn friendly_app_name(exe: &str) -> String {
    let base = exe.trim_end_matches(".exe").to_lowercase();
    let known = [
        ("winword", "Word"), ("outlook", "Outlook"), ("olk", "Outlook"), ("excel", "Excel"),
        ("powerpnt", "PowerPoint"), ("onenote", "OneNote"), ("chrome", "a web browser"),
        ("msedge", "a web browser"), ("firefox", "a web browser"), ("brave", "a web browser"),
        ("dia", "a web browser"), ("arc", "a web browser"), ("slack", "Slack"), ("teams", "Teams"),
        ("ms-teams", "Teams"), ("whatsapp", "WhatsApp"), ("discord", "Discord"), ("notepad", "Notepad"),
        ("notion", "Notion"), ("obsidian", "Obsidian"), ("claude", "a chat with an AI assistant"),
        ("chatgpt", "a chat with an AI assistant"), ("telegram", "Telegram"),
    ];
    for (k, v) in known {
        if base == k {
            return v.to_string();
        }
    }
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Drops suggestions that would read as nonsense: no words, chat or code
/// scaffolding, repeating what was just typed, or the same word over and over.
/// Also ends the suggestion at the end of a sentence.
pub fn polish(before: &str, suggestion: &str) -> Option<String> {
    let mut s = suggestion.to_string();
    if !s.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    // A bare number (no letters) out of nowhere is noise; keep it only when
    // numbers are already being typed nearby.
    if !s.chars().any(|c| c.is_alphabetic()) {
        let tail: String = before.chars().rev().take(20).collect();
        if !tail.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
    }
    let lower = s.to_lowercase();
    for bad in ["<|", "user:", "assistant:", "###", "http", "```", "text typed in", "this person wrote", "\u{fffd}"] {
        if lower.contains(bad) {
            return None;
        }
    }
    // After a typed space, a suggestion can't start with closing punctuation.
    if before.ends_with(' ') {
        s = s.trim_start_matches(|c: char| ",.;:!?)]}".contains(c)).trim_start().to_string();
    }
    // Same word three times in a row is a loop.
    let words: Vec<String> = s.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]) {
        return None;
    }
    // Copying a phrase the user just wrote isn't a suggestion.
    if words.len() >= 3 {
        let tail: String = before.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
        if tail.to_lowercase().contains(s.trim().to_lowercase().as_str()) {
            return None;
        }
    }
    // Stop at the end of the first sentence (keep its punctuation).
    let mut end = None;
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if ".!?".contains(c) {
            let next_is_space = chars.get(k + 1).map(|&(_, n)| n.is_whitespace()).unwrap_or(true);
            if next_is_space && s[..i].split_whitespace().count() >= 2 {
                end = Some(i + c.len_utf8());
                break;
            }
        }
    }
    if let Some(e) = end {
        s.truncate(e);
    }
    let s = s.trim_end().to_string();
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

// ---------------------------------------------------------- autocorrect ---

/// The word just finished before the caret and what follows it, for text that
/// ends in a space or punctuation: "I saw teh " -> ("teh", " "). None when the
/// text doesn't end that way or the word isn't worth checking (too short, has
/// digits, looks like a name, acronym, address or code).
pub fn finished_word(before: &str) -> Option<(String, String)> {
    let tail_len = before
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace() || ".,;:!?".contains(*c))
        .count();
    if tail_len == 0 || tail_len > 2 {
        return None;
    }
    let chars: Vec<char> = before.chars().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    if tail.contains('\n') || !tail.ends_with(' ') && !".,;:!?".contains(tail.chars().last()?) {
        return None;
    }
    let head = &chars[..chars.len() - tail_len];
    let word_len = head.iter().rev().take_while(|c| c.is_alphabetic() || **c == '\'').count();
    if word_len < 3 || word_len > 24 {
        return None;
    }
    // Part of something longer, like an email address, link, path or number.
    if let Some(prev) = head.iter().rev().nth(word_len) {
        if !prev.is_whitespace() && !"\"(".contains(*prev) {
            return None;
        }
    }
    let word: String = head[head.len() - word_len..].iter().collect();
    if word.starts_with('\'') || word.ends_with('\'') {
        return None;
    }
    let upper = word.chars().filter(|c| c.is_uppercase()).count();
    if upper > 1 {
        return None; // ACRONYM or CamelCase
    }
    if upper == 1 {
        // A capital mid-sentence is probably a name: leave it alone.
        let before_word: String = head[..head.len() - word_len].iter().collect();
        let t = before_word.trim_end();
        let sentence_start = t.is_empty() || t.ends_with(['.', '!', '?', '\n']);
        if !sentence_start || !word.chars().next().is_some_and(|c| c.is_uppercase()) {
            return None;
        }
    }
    Some((word, tail))
}

/// Edit distance counting a swap of two neighbouring letters as one edit.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

/// Picks a safe correction from the spell checker's suggestions: close to what
/// was typed (one slip for short words, two for longer ones), a single word,
/// and with the first letter's case kept.
pub fn pick_correction(word: &str, suggestions: &[String]) -> Option<String> {
    let lower = word.to_lowercase();
    let max = if word.chars().count() <= 5 { 1 } else { 2 };
    let first = suggestions.first()?;
    if first.contains(' ') || first.contains('-') {
        return None;
    }
    let cand = first.to_lowercase();
    if cand == lower || edit_distance(&lower, &cand) > max {
        return None;
    }
    let mut out = cand;
    if word.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut c = out.chars();
        out = match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => out,
        };
    }
    Some(out)
}

// --------------------------------------------------------------- rewrite ---

/// The sentence just before the caret, with any spaces after it, for
/// rewriting when nothing is selected: "Hi. i cant come tomorow " ->
/// "i cant come tomorow ". None when there is no sentence there.
pub fn last_sentence(before: &str) -> Option<String> {
    let body = before.trim_end_matches([' ', '\t']);
    if body.trim().is_empty() || body.ends_with('\n') {
        return None;
    }
    // Skip the full stop (or ! or ?) that ends the sentence itself.
    let core = body.trim_end_matches(['.', '!', '?']);
    let start = core
        .char_indices()
        .rev()
        .find(|(_, c)| matches!(c, '.' | '!' | '?' | '\n'))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let sentence = before[start..].trim_start_matches([' ', '\t']);
    if sentence.split_whitespace().count() < 2 {
        return None;
    }
    Some(sentence.to_string())
}

/// Puts the original's leading and trailing spaces around a rewritten sentence.
pub fn keep_spacing(original: &str, rewritten: &str) -> String {
    let lead: String = original.chars().take_while(|c| c.is_whitespace()).collect();
    let trail: String = original.chars().rev().take_while(|c| c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{lead}{}{trail}", rewritten.trim())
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
    fn prompt_has_app_context() {
        let none = Extras::default();
        let p = build_prompt("outlook.exe", "Re: Invoice", "Hi Sarah,", true, &none);
        assert_eq!(p, "Text typed in Outlook (\"Re: Invoice\"):\n\nHi Sarah,");
        assert_eq!(build_prompt("x.exe", "t", "abc", false, &none), "abc");
        assert_eq!(friendly_app_name("chrome.exe"), "a web browser");
        assert_eq!(friendly_app_name("myapp.exe"), "Myapp");
        let ex = vec!["We ship on Fridays.".to_string()];
        let p = build_prompt("notepad.exe", "", "Hi", true, &Extras { examples: &ex, ..Default::default() });
        assert_eq!(p, "Some sentences this person wrote earlier:\n- We ship on Fridays.\n\nText typed in Notepad:\n\nHi");
        let p = build_prompt(
            "whatsapp.exe",
            "",
            "Hi",
            true,
            &Extras { about_you: "I'm an architect.\nI keep it short.", app_note: "Reply in English", examples: &ex },
        );
        assert_eq!(
            p,
            "About the writer: I'm an architect. I keep it short.\nWhen writing in WhatsApp: Reply in English\n\nSome sentences this person wrote earlier:\n- We ship on Fridays.\n\nText typed in WhatsApp:\n\nHi"
        );
    }

    #[test]
    fn polish_filters_and_trims() {
        assert_eq!(polish("I think ", "we should go. Then we can").as_deref(), Some("we should go."));
        assert_eq!(polish("Hi ", "..."), None);
        assert_eq!(polish("Hi ", "User: hello"), None);
        assert_eq!(polish("Hi ", "the the the end"), None);
        assert_eq!(polish("We met on Monday and agreed ", "on Monday and agreed").as_deref(), None);
        assert_eq!(polish("Hello ", ", world").as_deref(), Some("world"));
        assert_eq!(polish("It costs ", "3.5 dollars").as_deref(), Some("3.5 dollars"));
        assert_eq!(polish("Testing out the new version ", "4444"), None);
        assert_eq!(polish("Call me on 0977 ", "123 456").as_deref(), Some("123 456"));
        assert_eq!(polish("Thank", "s for the update").as_deref(), Some("s for the update"));
    }

    #[test]
    fn next_word_splits() {
        assert_eq!(next_word(" world again"), (" world".into(), " again".into()));
        assert_eq!(next_word("s for"), ("s".into(), " for".into()));
        assert_eq!(next_word("end"), ("end".into(), "".into()));
    }

    #[test]
    fn next_words_takes_several() {
        assert_eq!(next_words(" world again and", 1), (" world".into(), " again and".into()));
        assert_eq!(next_words(" world again and", 2), (" world again".into(), " and".into()));
        assert_eq!(next_words("s for the day", 3), ("s for the".into(), " day".into()));
        // Asking for more words than are left takes what is there.
        assert_eq!(next_words(" two words", 5), (" two words".into(), "".into()));
        // Zero is treated as one.
        assert_eq!(next_words(" one two", 0), (" one".into(), " two".into()));
    }

    #[test]
    fn finds_finished_words() {
        assert_eq!(finished_word("I saw teh "), Some(("teh".into(), " ".into())));
        assert_eq!(finished_word("Thsi is"), None);
        assert_eq!(finished_word("Thsi "), Some(("Thsi".into(), " ".into())));
        assert_eq!(finished_word("we met Kalusha "), None);
        assert_eq!(finished_word("see NASA "), None);
        assert_eq!(finished_word("mail me at a@b.com "), None);
        assert_eq!(finished_word("it's 2pm "), None);
        assert_eq!(finished_word("ok "), None);
        assert_eq!(finished_word("recieve, "), Some(("recieve".into(), ", ".into())));
        assert_eq!(finished_word("visit example.com "), None);
    }

    #[test]
    fn picks_close_corrections() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_correction("teh", &s(&["the", "ten"])).as_deref(), Some("the"));
        assert_eq!(pick_correction("Teh", &s(&["the"])).as_deref(), Some("The"));
        assert_eq!(pick_correction("recieve", &s(&["receive"])).as_deref(), Some("receive"));
        assert_eq!(pick_correction("abc", &s(&["xyz"])), None);
        assert_eq!(pick_correction("alot", &s(&["a lot"])), None);
        assert_eq!(pick_correction("wierd", &s(&[])), None);
        assert_eq!(edit_distance("teh", "the"), 1);
    }

    #[test]
    fn finds_the_sentence_to_rewrite() {
        assert_eq!(super::last_sentence("Hi Sam. i cant come tomorow ").as_deref(), Some("i cant come tomorow "));
        assert_eq!(super::last_sentence("i cant come tomorow.").as_deref(), Some("i cant come tomorow."));
        assert_eq!(super::last_sentence("First one! Second one? ").as_deref(), Some("Second one? "));
        assert_eq!(super::last_sentence("Line one\nthis is two").as_deref(), Some("this is two"));
        assert_eq!(super::last_sentence("Hello."), None);
        assert_eq!(super::last_sentence("   "), None);
        assert_eq!(super::keep_spacing("i cant come ", " I can't come."), "I can't come. ");
    }
}
