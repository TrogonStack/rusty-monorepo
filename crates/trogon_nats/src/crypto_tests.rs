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
