/// Installs the process-wide rustls crypto provider for the enabled backend
/// unless one is already installed, preferring `aws-lc-rs` when both are
/// enabled. A provider the application installed first is never replaced, which
/// avoids the panic rustls raises when two providers are linked and none is
/// chosen. With neither backend feature this does nothing and the application
/// must install a provider itself.
pub(crate) fn ensure_default_provider() {
    #[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
    install_if_missing();
}

#[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
fn install_if_missing() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    #[cfg(feature = "aws-lc-rs")]
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    // rustls deprecates the ring provider for lacking post-quantum key exchange,
    // which is the reason a consumer picks ring over aws-lc-rs in the first place.
    #[cfg(all(feature = "ring", not(feature = "aws-lc-rs")))]
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    // Losing a race to another installer is fine: a provider is set either way.
    let _ = provider.install_default();
}

#[cfg(test)]
mod tests {
    #[test]
    fn leaves_a_provider_installed_and_is_repeatable() {
        super::ensure_default_provider();
        super::ensure_default_provider();

        #[cfg(any(feature = "aws-lc-rs", feature = "ring"))]
        assert!(
            rustls::crypto::CryptoProvider::get_default().is_some(),
            "a provider is installed"
        );
    }
}
