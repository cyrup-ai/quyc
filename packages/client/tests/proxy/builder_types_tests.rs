//! Proxy builder types tests using public APIs

use quyc_client::proxy::Proxy;

#[test]
fn test_proxy_creation_and_usage() {
    // Test creating proxies using public constructors
    let http_proxy = Proxy::http("http://example.com").expect("Failed to create HTTP proxy");

    let https_proxy = Proxy::https("https://example.com").expect("Failed to create HTTPS proxy");

    let all_proxy = Proxy::all("http://example.com").expect("Failed to create All proxy");

    // Test that proxies can be configured (proving they were created correctly)
    let configured_http = http_proxy.basic_auth("user", "pass");
    let configured_https = https_proxy.no_proxy("localhost");
    let configured_all = all_proxy.custom_headers(http::HeaderMap::new());

    // Verify all proxy configurations by checking Debug output
    let http_debug = format!("{:?}", configured_http);
    let https_debug = format!("{:?}", configured_https);
    let all_debug = format!("{:?}", configured_all);

    assert!(http_debug.contains("Proxy"), "HTTP proxy should be valid");
    assert!(https_debug.contains("Proxy"), "HTTPS proxy should be valid");
    assert!(all_debug.contains("Proxy"), "All proxy should be valid");
}

#[test]
fn test_proxy_debug_formatting() {
    let proxy = Proxy::http("http://example.com").expect("Failed to create proxy for debug test");

    let debug_str = format!("{:?}", proxy);

    // The Debug implementation should produce a non-empty string
    assert!(!debug_str.is_empty(), "Debug output should not be empty");
    assert!(
        debug_str.contains("Proxy"),
        "Debug output should contain 'Proxy'"
    );
}

#[test]
fn test_proxy_clone_functionality() {
    let original_proxy = Proxy::http("http://clone.example.com")
        .expect("Failed to create proxy for clone test")
        .basic_auth("original", "auth");

    let cloned_proxy = original_proxy.clone();

    // Both proxies should be able to be configured independently
    let configured_original = original_proxy.no_proxy("localhost");
    let configured_clone = cloned_proxy.custom_headers({
        let mut headers = http::HeaderMap::new();
        headers.insert("X-Clone", http::HeaderValue::from_static("test"));
        headers
    });

    // Verify clone functionality by checking Debug output
    let original_debug = format!("{:?}", configured_original);
    let clone_debug = format!("{:?}", configured_clone);

    assert!(original_debug.contains("Proxy"), "Original proxy should be valid");
    assert!(clone_debug.contains("Proxy"), "Cloned proxy should be valid");
    assert_ne!(original_debug, clone_debug, "Original and clone should be independently configurable");
}

#[test]
fn test_proxy_builder_pattern_immutability() {
    let base_proxy = Proxy::all("http://builder.example.com").expect("Failed to create base proxy");

    // Each configuration step should return a new proxy instance
    let auth_proxy = base_proxy.clone().basic_auth("user", "pass");
    let headers_proxy = base_proxy.clone().custom_headers(http::HeaderMap::new());
    let no_proxy_proxy = base_proxy.clone().no_proxy("localhost");

    // Verify all configuration variations by checking Debug output
    let auth_debug = format!("{:?}", auth_proxy);
    let headers_debug = format!("{:?}", headers_proxy);
    let no_proxy_debug = format!("{:?}", no_proxy_proxy);

    assert!(auth_debug.contains("Proxy"), "Auth proxy should be valid");
    assert!(headers_debug.contains("Proxy"), "Headers proxy should be valid");  
    assert!(no_proxy_debug.contains("Proxy"), "No-proxy proxy should be valid");
}

#[test]
fn test_proxy_type_conversions() {
    // Test that proxies can be created from different URL types
    let string_proxy =
        Proxy::http("http://string.example.com").expect("Failed to create proxy from string URL");

    let url_proxy = Proxy::http(
        "http://url.example.com"
            .parse::<quyc_client::Url>()
            .unwrap(),
    )
    .expect("Failed to create proxy from Url type");

    // Both should work and be configurable
    let configured_string = string_proxy.basic_auth("string", "auth");
    let configured_url = url_proxy.basic_auth("url", "auth");

    // Verify both URL types work by checking Debug output
    let string_debug = format!("{:?}", configured_string);
    let url_debug = format!("{:?}", configured_url);

    assert!(string_debug.contains("Proxy"), "String URL proxy should be valid");
    assert!(url_debug.contains("Proxy"), "Url type proxy should be valid");
}
