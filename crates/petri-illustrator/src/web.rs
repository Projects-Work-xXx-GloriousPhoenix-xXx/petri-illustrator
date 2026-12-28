//! Asking addresses on the internet.

use std::time::Duration;

/// Who asks: only the program's name.
const NAME: &str = "petri-illustrator";

/// What asks, for at most `patience` a question.
pub(crate) fn agent(patience: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // The certificates the system trusts: also those of a company's or an antivirus's own.
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .timeout_global(Some(patience))
        .timeout_connect(Some(Duration::from_secs(20)))
        .user_agent(NAME)
        .tls_config(tls)
        .build()
        .into()
}
