//! TLS configuration and server setup
//!
//! Provides HTTPS support using rustls with configurable certificates.

use std::{fs::File, io::BufReader, sync::Arc};

use anyhow::{Context, Result};
use rustls::ServerConfig;
use rustls_pemfile::{certs, pkcs8_private_keys, rsa_private_keys};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// TLS configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlsConfig {
    /// Enable TLS (default: false)
    #[serde(default)]
    pub enabled: bool,

    /// Path to the certificate file (PEM format)
    pub cert_path: Option<String>,

    /// Path to the private key file (PEM format)
    pub key_path: Option<String>,

    /// Minimum TLS version (1.2 or 1.3, default: 1.2)
    #[serde(default = "default_min_version")]
    pub min_version: String,
}

fn default_min_version() -> String {
    "1.2".to_string()
}

impl Default for TlsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cert_path: None,
            key_path: None,
            min_version: default_min_version(),
        }
    }
}

impl TlsConfig {
    /// Create a TLS acceptor from the configuration
    pub fn create_acceptor(&self) -> Result<TlsAcceptor> {
        let cert_path = self
            .cert_path
            .as_ref()
            .context("TLS enabled but cert_path not specified")?;
        let key_path = self
            .key_path
            .as_ref()
            .context("TLS enabled but key_path not specified")?;

        let certs = load_certs(cert_path)?;
        let key = load_private_key(key_path)?;

        let config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .context("Failed to configure TLS")?;

        Ok(TlsAcceptor::from(Arc::new(config)))
    }
}

/// Load certificates from a PEM file
fn load_certs(path: &str) -> Result<Vec<rustls::pki_types::CertificateDer<'static>>> {
    let file = File::open(path).with_context(|| format!("Failed to open cert file: {}", path))?;
    let mut reader = BufReader::new(file);

    let certs: Vec<_> = certs(&mut reader)
        .collect::<Result<Vec<_>, _>>()
        .context("Failed to parse certificates")?;

    if certs.is_empty() {
        anyhow::bail!("No certificates found in {}", path);
    }

    tracing::info!("Loaded {} certificate(s) from {}", certs.len(), path);
    Ok(certs)
}

/// Load a private key from a PEM file
fn load_private_key(path: &str) -> Result<rustls::pki_types::PrivateKeyDer<'static>> {
    let file = File::open(path).with_context(|| format!("Failed to open key file: {}", path))?;
    let mut reader = BufReader::new(file);

    // Try PKCS#8 format first
    let pkcs8_keys: Vec<_> = pkcs8_private_keys(&mut reader)
        .filter_map(|k| k.ok())
        .collect();

    if !pkcs8_keys.is_empty() {
        tracing::info!("Loaded PKCS#8 private key from {}", path);
        return Ok(rustls::pki_types::PrivateKeyDer::Pkcs8(
            pkcs8_keys.into_iter().next().unwrap(),
        ));
    }

    // Try RSA format
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let rsa_keys: Vec<_> = rsa_private_keys(&mut reader)
        .filter_map(|k| k.ok())
        .collect();

    if !rsa_keys.is_empty() {
        tracing::info!("Loaded RSA private key from {}", path);
        return Ok(rustls::pki_types::PrivateKeyDer::Pkcs1(
            rsa_keys.into_iter().next().unwrap(),
        ));
    }

    anyhow::bail!("No valid private key found in {}", path);
}

/// Serve with TLS enabled
pub async fn serve_with_tls(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    app: axum::Router,
) -> Result<()> {
    use std::convert::Infallible;

    use hyper::service::service_fn;
    use hyper_util::{
        rt::{TokioExecutor, TokioIo},
        server::conn::auto::Builder,
    };
    use tower::ServiceExt;

    loop {
        let (stream, addr) = listener.accept().await?;
        let acceptor = acceptor.clone();
        let app = app.clone();

        tokio::spawn(async move {
            match acceptor.accept(stream).await {
                Ok(tls_stream) => {
                    let io = TokioIo::new(tls_stream);
                    let service = app.clone();

                    let hyper_service =
                        service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                            let service = service.clone();
                            async move {
                                let (parts, body) = req.into_parts();
                                let body = axum::body::Body::new(body);
                                let req = axum::http::Request::from_parts(parts, body);

                                let response = service.oneshot(req).await.unwrap_or_else(|_| {
                                    axum::http::Response::builder()
                                        .status(500)
                                        .body(axum::body::Body::empty())
                                        .unwrap()
                                });
                                Ok::<_, Infallible>(response)
                            }
                        });

                    if let Err(e) = Builder::new(TokioExecutor::new())
                        .serve_connection(io, hyper_service)
                        .await
                    {
                        tracing::error!(error = %e, addr = %addr, "Error serving TLS connection");
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, addr = %addr, "TLS handshake failed");
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_tls_config() {
        let config = TlsConfig::default();
        assert!(!config.enabled);
        assert!(config.cert_path.is_none());
        assert!(config.key_path.is_none());
        assert_eq!(config.min_version, "1.2");
    }
}
