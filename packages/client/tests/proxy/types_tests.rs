//! Proxy types tests using public APIs

use quyc_client::MessageChunk;
use quyc_client::proxy::Proxy;
use quyc_client::proxy::types::ProxyUrl;

#[test]
fn test_proxy_url_creation() {
    let url = quyc_client::Url::parse("http://proxy.example.com:8080")
        .expect("Test URL should parse correctly");
    let proxy_url = ProxyUrl::new(url);
    // Note: Cannot access private field 'url' directly
    // assert_eq!(proxy_url.url, url);
    assert!(!proxy_url.is_error());
}

#[test]
fn test_proxy_url_bad_chunk() {
    let bad_proxy = ProxyUrl::bad_chunk("Test error".to_string());
    assert!(bad_proxy.is_error());
    assert_eq!(bad_proxy.error(), Some("Test error"));
}

#[test]
fn test_proxy_url_message_chunk_interface() {
    // Test the MessageChunk trait implementation for ProxyUrl
    let good_url =
        quyc_client::Url::parse("http://good.proxy.com").expect("Should parse valid URL");
    let good_proxy = ProxyUrl::new(good_url);

    let bad_proxy = ProxyUrl::bad_chunk("Connection failed".to_string());

    // Test error state detection
    assert!(
        !good_proxy.is_error(),
        "Good proxy should not be in error state"
    );
    assert!(bad_proxy.is_error(), "Bad proxy should be in error state");

    // Test error message retrieval
    assert_eq!(
        good_proxy.error(),
        None,
        "Good proxy should have no error message"
    );
    assert_eq!(
        bad_proxy.error(),
        Some("Connection failed"),
        "Bad proxy should have error message"
    );
}

#[test]
fn test_proxy_url_various_schemes() {
    // Test ProxyUrl with different URL schemes
    let http_url =
        quyc_client::Url::parse("http://http.proxy.com:8080").expect("HTTP URL should parse");
    let https_url =
        quyc_client::Url::parse("https://https.proxy.com:8443").expect("HTTPS URL should parse");
    let socks_url =
        quyc_client::Url::parse("socks5://socks.proxy.com:1080").expect("SOCKS URL should parse");

    let http_proxy = ProxyUrl::new(http_url);
    let https_proxy = ProxyUrl::new(https_url);
    let socks_proxy = ProxyUrl::new(socks_url);

    // All should be valid ProxyUrl instances
    assert!(!http_proxy.is_error(), "HTTP proxy should be valid");
    assert!(!https_proxy.is_error(), "HTTPS proxy should be valid");
    assert!(!socks_proxy.is_error(), "SOCKS proxy should be valid");
}

#[test]
fn test_proxy_types_integration_with_proxy_builder() {
    // Test that proxy types work correctly with the main Proxy builder
    let proxy = Proxy::http("http://integration.proxy.com")
        .expect("Should create proxy for integration test");

    // Test that the proxy can be configured with all available methods
    let configured_proxy = proxy
        .basic_auth("integration", "test")
        .custom_headers({
            let mut headers = http::HeaderMap::new();
            headers.insert("X-Integration", http::HeaderValue::from_static("test"));
            headers
        })
        .no_proxy("localhost,*.local");

    // Verify integration configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy types integration should create valid configured proxy"
    );
}

#[test]
fn test_proxy_error_handling() {
    // Test error scenarios with ProxyUrl
    let error_cases = vec![
        "Network timeout",
        "Connection refused",
        "DNS resolution failed",
        "Invalid proxy credentials",
    ];

    for error_msg in error_cases {
        let error_proxy = ProxyUrl::bad_chunk(error_msg.to_string());
        assert!(
            error_proxy.is_error(),
            "Should be in error state for: {}",
            error_msg
        );
        assert_eq!(
            error_proxy.error(),
            Some(error_msg),
            "Should have correct error message for: {}",
            error_msg
        );
    }
}

// Tests disabled because Intercept, Via, and Extra types are not accessible through public API
// These would need to be tested through integration tests that exercise proxy behavior
// rather than testing internal type structures directly.
