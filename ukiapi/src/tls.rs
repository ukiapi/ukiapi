//! Post-quantum hybrid TLS 1.3 termination (feature `tls`).
//!
//! Key exchange prefers the hybrid group `X25519MLKEM768` (ML-KEM-768,
//! FIPS 203, combined with X25519) via the rustls `aws_lc_rs` provider,
//! with classical `X25519`/`SECP256R1` fallback for clients that do not
//! offer the hybrid group. This protects recorded traffic against
//! harvest-now-decrypt-later attacks. Certificates remain classical
//! (ECDSA/RSA): public WebPKI does not issue ML-DSA certificates yet.
//!
//! Plain-HTTP serving is unchanged for deployments that terminate TLS at
//! a reverse proxy/CDN; enable `X25519MLKEM768` there instead.

use rustls::crypto::{aws_lc_rs, CryptoProvider};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Key-exchange groups in preference order: post-quantum hybrid first,
/// classical fallback after. Exposed for tests, demos, and ops checks.
pub fn kx_group_names() -> [&'static str; 3] {
    ["X25519MLKEM768", "X25519", "SECP256R1"]
}

/// The aws-lc-rs provider pinned to [`kx_group_names`] order. Pinning the
/// list explicitly prevents a silent classical-only downgrade if provider
/// defaults change.
pub fn pq_crypto_provider() -> CryptoProvider {
    CryptoProvider {
        kx_groups: vec![
            aws_lc_rs::kx_group::X25519MLKEM768,
            aws_lc_rs::kx_group::X25519,
            aws_lc_rs::kx_group::SECP256R1,
        ],
        ..aws_lc_rs::default_provider()
    }
}

/// Errors building a TLS server configuration.
#[derive(Debug)]
pub enum TlsError {
    /// Reading a PEM file failed.
    Io(std::io::Error),
    /// PEM parsing or rustls configuration failed.
    Config(String),
}

impl fmt::Display for TlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "tls io error: {e}"),
            Self::Config(m) => write!(f, "tls config error: {m}"),
        }
    }
}

impl std::error::Error for TlsError {}

impl From<std::io::Error> for TlsError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Certificate/key PEM paths for in-process TLS termination.
#[derive(Debug, Clone)]
pub struct TlsConfig {
    /// PEM certificate chain path.
    pub cert_path: PathBuf,
    /// PEM private key path (PKCS#8, PKCS#1, or SEC1).
    pub key_path: PathBuf,
}

impl TlsConfig {
    /// Config from certificate and key PEM paths.
    pub fn from_pem_files(cert_path: impl Into<PathBuf>, key_path: impl Into<PathBuf>) -> Self {
        Self {
            cert_path: cert_path.into(),
            key_path: key_path.into(),
        }
    }

    /// Config from `UKIAPI_TLS_CERT` / `UKIAPI_TLS_KEY` environment variables.
    pub fn from_env() -> Result<Self, TlsError> {
        let cert = std::env::var("UKIAPI_TLS_CERT")
            .map_err(|_| TlsError::Config("UKIAPI_TLS_CERT is not set".into()))?;
        let key = std::env::var("UKIAPI_TLS_KEY")
            .map_err(|_| TlsError::Config("UKIAPI_TLS_KEY is not set".into()))?;
        Ok(Self::from_pem_files(cert, key))
    }

    /// Build the rustls server config: TLS 1.3 only, hybrid PQ key
    /// exchange preferred, classical fallback, no client auth.
    pub fn server_config(&self) -> Result<Arc<ServerConfig>, TlsError> {
        let certs = load_certs(&self.cert_path)?;
        let key = load_key(&self.key_path)?;
        let config = ServerConfig::builder_with_provider(Arc::new(pq_crypto_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| TlsError::Config(e.to_string()))?
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|e| TlsError::Config(e.to_string()))?;
        Ok(Arc::new(config))
    }
}

fn load_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    let pem = std::fs::read(path)?;
    let certs: Vec<_> = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<_, _>>()
        .map_err(|e| TlsError::Config(format!("certificate PEM: {e}")))?;
    if certs.is_empty() {
        return Err(TlsError::Config("no certificates in PEM file".into()));
    }
    Ok(certs)
}

fn load_key(path: &Path) -> Result<PrivateKeyDer<'static>, TlsError> {
    let pem = std::fs::read(path)?;
    PrivateKeyDer::from_pem_slice(&pem)
        .map_err(|e| TlsError::Config(format!("private key PEM: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pq_group_is_preferred_with_classical_fallback() {
        assert_eq!(kx_group_names()[0], "X25519MLKEM768");
        let provider = pq_crypto_provider();
        let names: Vec<String> = provider
            .kx_groups
            .iter()
            .map(|g| format!("{:?}", g.name()))
            .collect();
        assert_eq!(names.len(), 3);
        assert!(names[0].contains("X25519MLKEM768"), "{names:?}");
        assert!(names[1].contains("X25519"), "{names:?}");
    }

    #[test]
    fn missing_pem_files_error() {
        let cfg = TlsConfig::from_pem_files("/nonexistent/cert.pem", "/nonexistent/key.pem");
        assert!(cfg.server_config().is_err());
    }
}
