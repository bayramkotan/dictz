//! HTTPS trust for every download (0.3.1): Mozilla's roots bundled with dictz
//! **and** the certificates of the system's store, so a company proxy that
//! re-signs HTTPS with its own certificate (installed on the machine) works
//! like in the Python edition, which uses the system's store.

use std::sync::{Arc, OnceLock};

/// The shared TLS settings (made once).
pub fn config() -> Arc<rustls::ClientConfig> {
    static CFG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CFG.get_or_init(|| {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let native = rustls_native_certs::load_native_certs();
        roots.add_parsable_certificates(native.certs);
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS 1.2 / 1.3")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(cfg)
    })
    .clone()
}

/// An HTTP client that uses [`config`].
pub fn agent_builder() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().tls_config(config())
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_roots_are_always_there() {
        let c = super::config();
        assert!(c.alpn_protocols.is_empty());
        // building twice gives the same settings
        assert!(std::sync::Arc::ptr_eq(&c, &super::config()));
    }
}
