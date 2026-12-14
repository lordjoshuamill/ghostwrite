//! The model library inside the app: a hand-picked list of small open models
//! from the Ollama library, and a search of GGUF models on Hugging Face.
//! Models from Meta (Llama and its fine-tunes) are left out on purpose.

/// A model picked for Ghostwrite, with what it's good for.
pub struct Pick {
    pub name: &'static str,
    pub maker: &'static str,
    pub size: &'static str,
    pub about: &'static str,
    pub tags: &'static [&'static str],
}

/// Sizes are the download sizes listed on ollama.com in December 2026.
pub const PICKS: [Pick; 11] = [
    Pick { name: "qwen2.5:0.5b-base", maker: "Alibaba Qwen", size: "398 MB", about: "Continues your writing instead of answering it. The best fit for most PCs.", tags: &["Recommended", "Fast"] },
    Pick { name: "gemma3:270m", maker: "Google", size: "292 MB", about: "Tiny and very quick. A good choice for older PCs.", tags: &["Fast", "Tiny"] },
    Pick { name: "qwen3:0.6b", maker: "Alibaba Qwen", size: "523 MB", about: "A newer small model, a little smarter. Chat style.", tags: &["Fast"] },
    Pick { name: "smollm2:360m", maker: "Hugging Face", size: "726 MB", about: "Small and light, best in English.", tags: &["Fast"] },
    Pick { name: "gemma3:1b", maker: "Google", size: "806 MB", about: "Good with many languages. Chat style.", tags: &["Languages"] },
    Pick { name: "qwen2.5:1.5b", maker: "Alibaba Qwen", size: "986 MB", about: "Smarter, a little slower. Chat style, so suggestions can drift.", tags: &[] },
    Pick { name: "qwen3:1.7b", maker: "Alibaba Qwen", size: "1.4 GB", about: "Stronger writing for PCs with more memory.", tags: &[] },
    Pick { name: "smollm2:1.7b", maker: "Hugging Face", size: "1.8 GB", about: "The larger SmolLM, steady in English.", tags: &[] },
    Pick { name: "phi4-mini", maker: "Microsoft", size: "2.5 GB", about: "Careful and clear. Needs a fast PC for live suggestions.", tags: &["Heavy"] },
    Pick { name: "gemma3:4b", maker: "Google", size: "3.4 GB", about: "Much stronger, much slower. Best with a graphics card.", tags: &["Heavy", "Languages"] },
    Pick { name: "gemma4:e2b", maker: "Google", size: "4.6 GB", about: "The model Cotypist uses on Mac. Strong but heavy.", tags: &["Heavy"] },
];

/// A GGUF model found on Hugging Face.
#[derive(Clone, Debug)]
pub struct HfModel {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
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
            Some(HfModel { id, downloads: m["downloads"].as_u64().unwrap_or(0), likes: m["likes"].as_u64().unwrap_or(0) })
        })
        .filter(|m| allowed(&m.id))
        .take(24)
        .collect())
}

/// Checks the search works, for GitHub's build machine:
/// `ghostwrite.exe --library-selftest`.
pub fn selftest() -> Result<String, String> {
    let found = search_hf("qwen")?;
    if found.is_empty() {
        return Err("the search found nothing".into());
    }
    Ok(format!("found {} models, first {}", found.len(), found[0].id))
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
