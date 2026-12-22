//! Checks GitHub Releases for a newer build, downloads it and installs it, so
//! updating takes one button instead of a trip to the browser.
//!
//! Every build of main is published as a release tagged `build-N` with a
//! `Ghostwrite.exe` asset. This copy knows its own build number (from the build
//! that made it), so a release with a higher number is newer.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;

/// Where releases are published.
pub const RELEASE_REPO: &str = "lordjoshuamill/ghostwrite";

#[derive(Clone, Debug)]
pub struct Release {
    pub build: u32,
    pub exe_url: String,
    pub size: u64,
    /// "sha256:..." when GitHub provides it.
    pub digest: Option<String>,
}

/// This copy's build number; 0 for a local build.
pub fn current_build() -> u32 {
    env!("GHOSTWRITE_BUILD").parse().unwrap_or(0)
}

fn agent() -> Result<ureq::Agent, String> {
    crate::net::agent()
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(404, _) => "the update server can't see any releases yet".to_string(),
        ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => {
            "GitHub asked to wait a little before checking again. Try again in a few minutes".to_string()
        }
        ureq::Error::Status(code, _) => format!("the update server answered {code}"),
        ureq::Error::Transport(t) => match t.message() {
            Some(m) => format!("couldn't reach the update server ({}: {m})", t.kind()),
            None => format!("couldn't reach the update server ({})", t.kind()),
        },
    }
}

/// The newest published release, whatever this copy's build is.
pub fn latest() -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{RELEASE_REPO}/releases/latest");
    let mut req = agent()?.get(&url).set("Accept", "application/vnd.github+json");
    // Only GitHub's build machine sets this, so its shared address doesn't run
    // into GitHub's limit for anonymous checks.
    if let Ok(token) = std::env::var("GHOSTWRITE_GITHUB_TOKEN") {
        if !token.is_empty() {
            req = req.set("Authorization", &format!("Bearer {token}"));
        }
    }
    let resp = req.call().map_err(describe)?;
    let v: serde_json::Value = resp.into_json().map_err(|e| format!("unexpected answer: {e}"))?;
    let tag = v["tag_name"].as_str().unwrap_or("");
    let build: u32 = tag.trim_start_matches("build-").parse().map_err(|_| format!("unexpected release name {tag}"))?;
    let asset = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str() == Some("Ghostwrite.exe")))
        .ok_or("the newest release has no Ghostwrite.exe to download yet")?;
    let exe_url = asset["browser_download_url"].as_str().unwrap_or("").to_string();
    if !exe_url.starts_with("https://github.com/") {
        return Err("the download address doesn't look right".into());
    }
    Ok(Release {
        build,
        exe_url,
        size: asset["size"].as_u64().unwrap_or(0),
        digest: asset["digest"].as_str().map(String::from),
    })
}

/// The newest release, or None when this copy is already up to date.
pub fn check() -> Result<Option<Release>, String> {
    let rel = latest()?;
    Ok(if rel.build > current_build() { Some(rel) } else { None })
}

/// How often the tray copy looks for a new build.
pub const BACKGROUND_EVERY_SECS: u64 = 4 * 60 * 60;
/// The first background look, a little after Ghostwrite starts.
pub const BACKGROUND_FIRST_SECS: u64 = 90;

fn notified_path() -> PathBuf {
    crate::config::config_path().with_file_name("update.json")
}

/// The newest build a notification was already shown for, so the same build
/// is only announced once. Kept apart from config.json so an open app window
/// saving its settings can't undo it.
pub fn notified_build() -> u32 {
    std::fs::read_to_string(notified_path())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v["notified_build"].as_u64())
        .unwrap_or(0) as u32
}

pub fn set_notified_build(build: u32) {
    let _ = std::fs::write(notified_path(), serde_json::json!({ "notified_build": build }).to_string());
}

/// Whether a background check that found `found` should show a notification.
pub fn should_notify(found: u32, current: u32, notified: u32) -> bool {
    found > current && found > notified
}

/// Checks the whole update path without installing anything: finds the newest
/// release, downloads its exe and checks it against the published digest.
/// Run as `ghostwrite.exe --update-selftest`; GitHub's build machine runs it.
pub fn selftest() -> Result<String, String> {
    let rel = latest()?;
    let path = download(&rel, |_| {})?;
    let _ = std::fs::remove_file(&path);
    Ok(format!("downloaded and checked build {} ({} bytes, digest {})", rel.build, rel.size, if rel.digest.is_some() { "matched" } else { "not published" }))
}

/// Downloads the new exe to a temporary folder, reporting progress from 0 to 1.
pub fn download(rel: &Release, mut progress: impl FnMut(f32)) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("Ghostwrite-update");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("Ghostwrite-build-{}.exe", rel.build));
    let resp = agent()?.get(&rel.exe_url).call().map_err(|e| format!("download failed: {}", describe(e)))?;
    let total = resp
        .header("Content-Length")
        .and_then(|h| h.parse::<u64>().ok())
        .unwrap_or(rel.size)
        .max(1);
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(&path).map_err(|e| format!("couldn't save the download: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut got = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("couldn't save the download: {e}"))?;
        got += n as u64;
        progress((got as f32 / total as f32).min(1.0));
    }
    drop(file);
    if rel.size > 0 && got != rel.size {
        let _ = std::fs::remove_file(&path);
        return Err("the download was incomplete. Try again".into());
    }
    if let Some(d) = &rel.digest {
        let want = d.trim_start_matches("sha256:").to_lowercase();
        let have: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if want != have {
            let _ = std::fs::remove_file(&path);
            return Err("the download didn't match the published file, so it wasn't installed".into());
        }
    }
    Ok(path)
}

/// Starts the downloaded copy, which installs itself over this one and opens
/// the app window again. This window closes as part of that.
pub fn install(path: &PathBuf) -> Result<(), String> {
    std::process::Command::new(path)
        .arg("--install-silent")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("couldn't start the new version: {e}"))
}

#[cfg(test)]
mod tests {
    use super::should_notify;

    #[test]
    fn notifies_once_per_new_build() {
        // A newer build that hasn't been announced yet.
        assert!(should_notify(41, 40, 0));
        assert!(should_notify(41, 40, 40));
        // Already announced: no second notification for the same build.
        assert!(!should_notify(41, 40, 41));
        // A later build after that one is announced again.
        assert!(should_notify(42, 40, 41));
        // Up to date, or a local build looking at an older release.
        assert!(!should_notify(40, 40, 0));
        assert!(!should_notify(39, 40, 0));
    }
}
