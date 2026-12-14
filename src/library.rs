//! The model library inside the app: a hand-picked list of small open models
//! from the Ollama library, and a search of GGUF models on Hugging Face.
//! Models from Meta (Llama and its fine-tunes) are left out on purpose.

/// A model picked for Ghostwrite, with what it's good for.
pub struct Pick {
    /// Which heading it's listed under.
    pub group: Group,
    pub name: &'static str,
    pub maker: &'static str,
    pub size: &'static str,
    pub about: &'static str,
    pub tags: &'static [&'static str],
}

/// The headings the library sorts models under, so someone who knows nothing
/// about models can still pick well.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    Best,
    Light,
    Strong,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Best => "Best for suggestions",
            Group::Light => "For older or slower PCs",
            Group::Strong => "Smarter, for fast PCs",
        }
    }
}

/// Sizes are the download sizes listed on ollama.com in December 2026.
pub const PICKS: [Pick; 11] = [
    Pick { group: Group::Best, name: "qwen2.5:0.5b-base", maker: "Alibaba Qwen", size: "398 MB", about: "Continues your writing instead of answering it. The best fit for most PCs.", tags: &["Recommended", "Fast"] },
    Pick { group: Group::Light, name: "gemma3:270m", maker: "Google", size: "292 MB", about: "Tiny and very quick. A good choice for older PCs.", tags: &["Fast", "Tiny"] },
    Pick { group: Group::Best, name: "qwen3:0.6b", maker: "Alibaba Qwen", size: "523 MB", about: "A newer small model, a little smarter. Chat style.", tags: &["Fast"] },
    Pick { group: Group::Light, name: "smollm2:360m", maker: "Hugging Face", size: "726 MB", about: "Small and light, best in English.", tags: &["Fast"] },
    Pick { group: Group::Best, name: "gemma3:1b", maker: "Google", size: "806 MB", about: "Good with many languages. Chat style.", tags: &["Languages"] },
    Pick { group: Group::Strong, name: "qwen2.5:1.5b", maker: "Alibaba Qwen", size: "986 MB", about: "Smarter, a little slower. Chat style, so suggestions can drift.", tags: &[] },
    Pick { group: Group::Strong, name: "qwen3:1.7b", maker: "Alibaba Qwen", size: "1.4 GB", about: "Stronger writing for PCs with more memory.", tags: &[] },
    Pick { group: Group::Strong, name: "smollm2:1.7b", maker: "Hugging Face", size: "1.8 GB", about: "The larger SmolLM, steady in English.", tags: &[] },
    Pick { group: Group::Strong, name: "phi4-mini", maker: "Microsoft", size: "2.5 GB", about: "Careful and clear. Needs a fast PC for live suggestions.", tags: &["Heavy"] },
    Pick { group: Group::Strong, name: "gemma3:4b", maker: "Google", size: "3.4 GB", about: "Much stronger, much slower. Best with a graphics card.", tags: &["Heavy", "Languages"] },
    Pick { group: Group::Strong, name: "gemma4:e2b", maker: "Google", size: "4.6 GB", about: "The model Cotypist uses on Mac. Strong but heavy.", tags: &["Heavy"] },
];

/// Hugging Face models picked for Ghostwrite: small text models that answer
/// fast enough to suggest as you type. Each one's line says what it's for.
/// GitHub's build machine checks that every one of these still exists.
pub struct HfPick {
    pub group: Group,
    pub id: &'static str,
    pub size: &'static str,
    pub about: &'static str,
}

pub const HF_PICKS: [HfPick; 9] = [
    HfPick { group: Group::Best, id: "Qwen/Qwen2.5-0.5B-Instruct-GGUF", size: "About 400 MB", about: "Qwen's own small model. Quick, good at everyday English." },
    HfPick { group: Group::Best, id: "unsloth/Qwen3-0.6B-GGUF", size: "About 500 MB", about: "A newer Qwen. A little smarter, still quick." },
    HfPick { group: Group::Best, id: "unsloth/gemma-3-1b-it-GGUF", size: "About 800 MB", about: "Google's Gemma. Good if you write in more than one language." },
    HfPick { group: Group::Light, id: "unsloth/gemma-3-270m-it-GGUF", size: "About 250 MB", about: "The smallest here. For older PCs; suggestions are simpler." },
    HfPick { group: Group::Light, id: "HuggingFaceTB/SmolLM2-360M-Instruct-GGUF", size: "About 400 MB", about: "Small and light, best in English." },
    HfPick { group: Group::Strong, id: "Qwen/Qwen2.5-1.5B-Instruct-GGUF", size: "About 1 GB", about: "Smarter suggestions; needs a newer PC to keep up." },
    HfPick { group: Group::Strong, id: "unsloth/Qwen3-1.7B-GGUF", size: "About 1.1 GB", about: "Stronger writing for PCs with more memory." },
    HfPick { group: Group::Strong, id: "HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF", size: "About 1 GB", about: "The larger SmolLM, steady in English." },
    HfPick { group: Group::Strong, id: "unsloth/gemma-3-4b-it-GGUF", size: "About 2.5 GB", about: "Much stronger and much slower. Best with a graphics card." },
];

/// What a search result is likely to be like, read from its name, in words
/// anyone can follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Billions of parameters, when the name says.
    pub billions: Option<f32>,
    /// Not a text model, or far too big to suggest as you type.
    pub unsuitable: bool,
    /// A plain description, like "Small and fast" or "Too big for live suggestions".
    pub note: String,
}

pub fn fit(id: &str) -> Fit {
    let l = id.to_lowercase();
    let name = l.rsplit('/').next().unwrap_or(&l);
    // Not for writing text: speech, pictures, video, embeddings.
    const NOT_TEXT: [&str; 16] = [
        "audio", "whisper", "tts", "speech", "voice", "vision", "-vl", "vl-", "clip", "embed", "diffusion", "flux", "wan2",
        "image", "video", "ocr",
    ];
    if NOT_TEXT.iter().any(|w| name.contains(w)) {
        return Fit { billions: None, unsuitable: true, note: "Not a writing model".into() };
    }
    let billions = size_in_name(name);
    let (unsuitable, note) = match billions {
        Some(b) if b <= 0.8 => (false, "Small and fast"),
        Some(b) if b <= 2.0 => (false, "Balanced"),
        Some(b) if b <= 4.5 => (false, "Slower, needs a fast PC"),
        Some(_) => (true, "Too big for live suggestions"),
        None => (false, "Size not given"),
    };
    Fit { billions, unsuitable, note: note.into() }
}

/// Reads "0.5B", "1.7B", "35B" or "270M" from a model's name.
fn size_in_name(name: &str) -> Option<f32> {
    let chars: Vec<char> = name.chars().collect();
    let mut best = None;
    for i in 0..chars.len() {
        if !(chars[i] == 'b' || chars[i] == 'm') || i == 0 || !chars[i - 1].is_ascii_digit() {
            continue;
        }
        // The letter after the unit mustn't continue a word ("1bit", "4mini").
        if chars.get(i + 1).map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
            continue;
        }
        let mut j = i;
        while j > 0 && (chars[j - 1].is_ascii_digit() || chars[j - 1] == '.') {
            j -= 1;
        }
        // "a3b" in "35b-a3b" is the active part of a mixture model, not its size.
        if j > 0 && chars[j - 1].is_ascii_alphabetic() {
            continue;
        }
        let num: String = chars[j..i].iter().collect();
        if let Ok(n) = num.parse::<f32>() {
            let b = if chars[i] == 'm' { n / 1000.0 } else { n };
            best = Some(best.map_or(b, |x: f32| x.max(b)));
        }
    }
    best
}

/// A GGUF model found on Hugging Face.
#[derive(Clone, Debug)]
pub struct HfModel {
    pub id: String,
    pub downloads: u64,
}

impl HfModel {
    /// The name Ollama downloads it by.
    pub fn ollama_name(&self) -> String {
        format!("hf.co/{}", self.id)
    }
}

/// Meta's models aren't offered.
pub fn allowed(id: &str) -> bool {
    let l = id.to_lowercase();
    !(l.contains("llama") || l.starts_with("meta-") || l.contains("/meta-"))
}

/// Searches Hugging Face for GGUF models, most downloaded first.
pub fn search_hf(query: &str) -> Result<Vec<HfModel>, String> {
    let agent = crate::net::agent()?;
    let mut req = agent
        .get("https://huggingface.co/api/models")
        .query("filter", "gguf")
        .query("sort", "downloads")
        .query("direction", "-1")
        .query("limit", "40");
    let q = query.trim();
    if !q.is_empty() {
        req = req.query("search", q);
    }
    let resp = req.call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("Hugging Face answered {code}"),
        ureq::Error::Transport(t) => format!("couldn't reach Hugging Face ({})", t.kind()),
    })?;
    let v: serde_json::Value = resp.into_json().map_err(|e| format!("unexpected answer: {e}"))?;
    let list = v.as_array().ok_or("unexpected answer from Hugging Face")?;
    Ok(list
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str().or_else(|| m["modelId"].as_str())?.to_string();
            Some(HfModel { id, downloads: m["downloads"].as_u64().unwrap_or(0) })
        })
        .filter(|m| allowed(&m.id))
        .take(24)
        .collect())
}

/// Checks the search works and every suggested model still exists, for
/// GitHub's build machine: `ghostwrite.exe --library-selftest`.
pub fn selftest() -> Result<String, String> {
    let found = search_hf("qwen")?;
    if found.is_empty() {
        return Err("the search found nothing".into());
    }
    let agent = crate::net::agent()?;
    for p in HF_PICKS.iter() {
        let url = format!("https://huggingface.co/api/models/{}", p.id);
        agent.get(&url).call().map_err(|e| format!("suggested model {} can't be found ({e})", p.id))?;
    }
    Ok(format!("found {} models, first {}; all {} suggested models exist", found.len(), found[0].id, HF_PICKS.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sizes_from_names() {
        assert_eq!(size_in_name("qwen2.5-0.5b-instruct-gguf"), Some(0.5));
        assert_eq!(size_in_name("qwen4-35b-a3b-gguf"), Some(35.0));
        assert_eq!(size_in_name("gemma-3-270m-it-gguf"), Some(0.27));
        assert_eq!(size_in_name("smollm2-1.7b-instruct-gguf"), Some(1.7));
        assert_eq!(size_in_name("inkling-2-mini-gguf"), None);
    }

    #[test]
    fn sorts_out_what_suits_suggestions() {
        assert!(fit("unsloth/Qwen4-35B-A3B-GGUF").unsuitable);
        assert!(fit("audio-cpp/audio.cpp-gguf").unsuitable);
        assert!(!fit("Qwen/Qwen2.5-0.5B-Instruct-GGUF").unsuitable);
        assert_eq!(fit("Qwen/Qwen2.5-0.5B-Instruct-GGUF").note, "Small and fast");
        assert!(allowed("Qwen/Qwen2.5-0.5B-Instruct-GGUF"));
        assert!(!allowed("bartowski/Llama-3.2-1B-Instruct-GGUF"));
    }
}

/// "1.2M", "34K", "980".
pub fn short_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{}K", n / 1_000)
    } else {
        n.to_string()
    }
}
