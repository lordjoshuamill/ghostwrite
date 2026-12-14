// Builds the Ghostwrite icon into the exe (Explorer, taskbar, tray, shortcuts).
fn main() {
    // Build number shown in the app (GitHub Actions run number, or "dev" locally).
    let build = std::env::var("GITHUB_RUN_NUMBER").unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=GHOSTWRITE_BUILD={build}");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    println!("cargo:rerun-if-changed=assets/ghostwrite.rc");
    println!("cargo:rerun-if-changed=assets/ghostwrite.ico");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target == "windows" {
        embed_resource::compile("assets/ghostwrite.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
