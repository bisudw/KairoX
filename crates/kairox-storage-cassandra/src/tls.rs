//! TLS to Cassandra (`client_encryption_options` on the Cassandra side).
//!
//! ```toml
//! [storage.cassandra.tls]
//! ca_file = "/etc/kairox/tls/cassandra-ca.pem"   # CA that signed the node certificates
//! cert_file = "/etc/kairox/tls/client.pem"       # optional: client certificate (mutual TLS)
//! key_file = "/etc/kairox/tls/client.key"
//! verify_hostname = false                        # default true
//! ```
//!
//! The driver connects to node IP addresses, so the node certificates need
//! the IPs as subject alternative names for hostname checks to pass. When
//! they do not, set `verify_hostname = false`: the chain is still checked
//! against `ca_file`, only the name check is skipped.

use kairox_core::{Error, Result};
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CassandraTls {
    pub ca_file: PathBuf,
    #[serde(default)]
    pub cert_file: Option<PathBuf>,
    #[serde(default)]
    pub key_file: Option<PathBuf>,
    #[serde(default = "yes")]
    pub verify_hostname: bool,
}

fn yes() -> bool {
    true
}

fn bad(path: &std::path::Path, e: impl std::fmt::Display) -> Error {
    Error::Storage(format!("cassandra tls: {}: {e}", path.display()))
}

impl CassandraTls {
    pub fn client_config(&self) -> Result<Arc<ClientConfig>> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let mut roots = RootCertStore::empty();
        let cas: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(&self.ca_file)
            .map_err(|e| bad(&self.ca_file, e))?
            .collect::<std::result::Result<_, _>>()
            .map_err(|e| bad(&self.ca_file, e))?;
        let (added, _) = roots.add_parsable_certificates(cas);
        if added == 0 {
            return Err(bad(&self.ca_file, "no CA certificates found"));
        }
        let webpki = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
            .build()
            .map_err(|e| bad(&self.ca_file, e))?;
        let verifier: Arc<dyn ServerCertVerifier> =
            if self.verify_hostname { webpki } else { Arc::new(SkipHostname(webpki)) };
        let builder = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| Error::Storage(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(verifier);
        let cfg = match (&self.cert_file, &self.key_file) {
            (Some(c), Some(k)) => {
                let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(c)
                    .map_err(|e| bad(c, e))?
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|e| bad(c, e))?;
                let key = PrivateKeyDer::from_pem_file(k).map_err(|e| bad(k, e))?;
                builder.with_client_auth_cert(certs, key).map_err(|e| bad(c, e))?
            }
            (None, None) => builder.with_no_client_auth(),
            _ => return Err(Error::Storage("cassandra tls: cert_file and key_file go together".into())),
        };
        Ok(Arc::new(cfg))
    }
}

/// Checks the chain against the CA but accepts any host name.
#[derive(Debug)]
struct SkipHostname(Arc<WebPkiServerVerifier>);

impl ServerCertVerifier for SkipHostname {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        match self.0.verify_server_cert(end_entity, intermediates, server_name, ocsp, now) {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            )) => Ok(ServerCertVerified::assertion()),
            other => other,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.0.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.0.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_verify_schemes()
    }
}
