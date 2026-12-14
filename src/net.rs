//! The one way Ghostwrite talks to the internet: GitHub for updates and
//! Hugging Face for the model library. Ollama on this PC is plain http and
//! doesn't need this.

use std::time::Duration;

/// An https client that uses Windows' own secure connections and certificate
/// store, and a proxy set in HTTPS_PROXY.
pub fn agent() -> Result<ureq::Agent, String> {
    // Without a TLS connector ureq can't open any https address, which is why
    // updates failed before build 30 with a connection error.
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("Windows couldn't set up a secure connection ({e})"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .try_proxy_from_env(true)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent("Ghostwrite")
        .build())
}
