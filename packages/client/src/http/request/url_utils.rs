//! URL utilities and safety mechanisms
//!
//! This module provides safe URL parsing with fallback mechanisms to prevent
//! application crashes from malformed URLs. It ensures graceful degradation
//! when URL parsing fails.

use std::sync::LazyLock;
use url::Url;

/// Safe fallback URL that is guaranteed to parse correctly
/// Used when URL parsing fails to prevent application crashes
pub static SAFE_FALLBACK_URL: LazyLock<Url> = LazyLock::new(|| {
    // This URL is guaranteed to parse and will never panic
    Url::parse("http://localhost:80/").unwrap_or_else(|_| {
        // If even this fails, try alternative safe URLs
        // This should never happen unless the system is completely broken
        Url::parse("http://127.0.0.1/").unwrap_or_else(|_| {
            // If all parsing fails, this indicates a completely broken URL library
            // Since we cannot use unsafe code, we panic with a clear message
            panic!("URL parsing library completely broken - cannot parse even basic URLs")
        })
    })
});

/// Create a guaranteed-safe URL with proper error recovery
///
/// This function attempts to parse the provided URL string, falling back to
/// a safe default URL if parsing fails. This ensures the application never
/// crashes due to malformed URLs while providing proper logging.
///
/// # Arguments
/// * `url_str` - The URL string to parse
///
/// # Returns
/// A valid `Url` instance, either parsed from input or a safe fallback
pub fn create_safe_url(url_str: &str) -> Url {
    match Url::parse(url_str) {
        Ok(url) => url,
        Err(e) => {
            tracing::warn!(
                target: "quyc::http::request",
                url = %url_str,
                error = %e,
                "URL parsing failed - using fallback"
            );
            SAFE_FALLBACK_URL.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_safe_url_valid() {
        let url = create_safe_url("https://example.com");
        assert_eq!(url.as_str(), "https://example.com/");
    }

    #[test]
    fn test_create_safe_url_invalid() {
        let url = create_safe_url("not-a-url");
        assert_eq!(url.as_str(), SAFE_FALLBACK_URL.as_str());
    }

    #[test]
    fn test_safe_fallback_url_is_valid() {
        let url = &*SAFE_FALLBACK_URL;
        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("localhost"));
        // Note: URL parsing may or may not include explicit port 80
        assert!(url.port().unwrap_or(80) == 80);
    }
}
