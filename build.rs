// Builds the Ghostwrite icon into the exe (Explorer, taskbar, tray, shortcuts).
fn main() {
    println!("cargo:rerun-if-changed=assets/ghostwrite.rc");
    println!("cargo:rerun-if-changed=assets/ghostwrite.ico");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target == "windows" {
        embed_resource::compile("assets/ghostwrite.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
