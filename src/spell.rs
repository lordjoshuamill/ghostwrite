//! Spell checking with the one built into Windows (the same one Edge and Word
//! use), so autocorrect needs no download and works offline.

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Globalization::{GetUserDefaultLocaleName, ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};

pub struct Speller {
    checker: ISpellChecker,
    pub language: String,
}

impl Speller {
    /// A checker for `wanted` ("en-GB", "en-US"), else the PC's language, else
    /// British or American English when Windows has no dictionary for it.
    /// "system" or "" means the PC's language. COM must already be set up on this thread.
    pub fn new(wanted: &str) -> Option<Self> {
        unsafe {
            let factory: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let mut buf = [0u16; 85];
            let n = GetUserDefaultLocaleName(&mut buf);
            let mine = if n > 1 { String::from_utf16_lossy(&buf[..(n - 1) as usize]) } else { String::new() };
            let wanted = if wanted == "system" { "" } else { wanted };
            for lang in [wanted, mine.as_str(), "en-GB", "en-US"] {
                if lang.is_empty() {
                    continue;
                }
                let tag = HSTRING::from(lang);
                if factory.IsSupported(&tag).map(|b| b.as_bool()).unwrap_or(false) {
                    if let Ok(checker) = factory.CreateSpellChecker(&tag) {
                        return Some(Speller { checker, language: lang.to_string() });
                    }
                }
            }
            None
        }
    }

    /// True when the word is spelled correctly (or can't be checked).
    pub fn is_correct(&self, word: &str) -> bool {
        unsafe {
            let Ok(errors) = self.checker.Check(&HSTRING::from(word)) else { return true };
            let mut err = None;
            errors.Next(&mut err).is_err() || err.is_none()
        }
    }

    /// Up to five suggestions, best first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let Ok(list) = self.checker.Suggest(&HSTRING::from(word)) else { return out };
            for _ in 0..5 {
                let mut item = [PWSTR::null()];
                let mut got = 0u32;
                if list.Next(&mut item, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                if let Ok(s) = item[0].to_string() {
                    out.push(s);
                }
                CoTaskMemFree(Some(item[0].0 as *const _));
            }
        }
        out
    }
}
