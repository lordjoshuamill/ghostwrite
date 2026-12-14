//! Stores what learning keeps (see learn.rs) in %APPDATA%\Ghostwrite\memory.bin,
//! encrypted with Windows DPAPI so only your Windows account can read it.

use crate::learn::Memory;
use std::path::PathBuf;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

pub fn path() -> PathBuf {
    crate::config::config_path().with_file_name("memory.bin")
}

fn protect(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        let ok = if encrypt {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        ok.ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData as *mut _));
        Some(bytes)
    }
}

pub fn load() -> Memory {
    let Ok(enc) = std::fs::read(path()) else { return Memory::default() };
    protect(&enc, false)
        .and_then(|plain| serde_json::from_slice(&plain).ok())
        .unwrap_or_default()
}

pub fn save(m: &Memory) {
    let Ok(plain) = serde_json::to_vec(m) else { return };
    if let Some(enc) = protect(&plain, true) {
        let _ = std::fs::write(path(), enc);
    }
}

/// How many sentences are kept.
pub fn count() -> usize {
    load().snippets.len()
}

/// Deletes everything learning kept.
pub fn forget() {
    let _ = std::fs::remove_file(path());
}
