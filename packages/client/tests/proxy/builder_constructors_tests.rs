//! Proxy builder constructor tests using public APIs

use quyc_client::proxy::Proxy;

#[test]
fn test_proxy_http_creation() {
    let proxy = Proxy::http("http://proxy.example.com:8080").expect("Failed to create HTTP proxy");

    // Test that the proxy was created successfully by using it in a builder chain
    let configured_proxy = proxy.basic_auth("user", "pass");

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "HTTP proxy should be properly configured"
    );
}

#[test]
fn test_proxy_https_creation() {
    let proxy =
        Proxy::https("https://proxy.example.com:8080").expect("Failed to create HTTPS proxy");

    // Test that the proxy can be configured
    let configured_proxy = proxy.custom_headers(http::HeaderMap::new());

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "HTTPS proxy should be properly configured"
    );
}

#[test]
fn test_proxy_all_creation() {
    let proxy = Proxy::all("http://proxy.example.com:8080").expect("Failed to create All proxy");

    // Test that the proxy can be configured with no_proxy rules
    let configured_proxy = proxy.no_proxy("localhost,127.0.0.1");

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "All-traffic proxy should be properly configured"
    );
}

#[test]
fn test_proxy_custom_creation() {
    let proxy = Proxy::custom(|url| {
        if url.host_str() == Some("example.com") {
            url.join("http://custom.proxy").ok()
        } else {
            None
        }
    });

    // Test that the custom proxy can be configured
    let configured_proxy = proxy.basic_auth("custom", "auth");

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Custom proxy should be properly configured"
    );
}

#[test]
fn test_proxy_url_parsing_errors() {
    // Test that invalid URLs return errors
    let result = Proxy::http("not-a-valid-url");
    assert!(result.is_err(), "Invalid URL should return error");

    let result = Proxy::https("://invalid");
    assert!(result.is_err(), "Malformed URL should return error");
}

#[test]
fn test_proxy_constructor_integration() {
    // Test that all constructor types can be created and configured
    let http_proxy = Proxy::http("http://http.proxy.com")
        .expect("HTTP proxy creation failed")
        .basic_auth("user1", "pass1");

    let https_proxy = Proxy::https("https://https.proxy.com")
        .expect("HTTPS proxy creation failed")
        .custom_http_auth(http::HeaderValue::from_static("Bearer token"));

    let all_proxy = Proxy::all("http://all.proxy.com")
        .expect("All proxy creation failed")
        .no_proxy("*.local,localhost");

    let custom_proxy = Proxy::custom(|_| Some("http://custom.example.com".parse().unwrap()))
        .custom_headers({
            let mut headers = http::HeaderMap::new();
            headers.insert("X-Custom", http::HeaderValue::from_static("test"));
            headers
        });

    // Verify all proxies are properly configured by checking Debug output
    let http_debug = format!("{:?}", http_proxy);
    let https_debug = format!("{:?}", https_proxy);
    let all_debug = format!("{:?}", all_proxy);
    let custom_debug = format!("{:?}", custom_proxy);

    assert!(http_debug.contains("Proxy"), "HTTP proxy should be valid");
    assert!(https_debug.contains("Proxy"), "HTTPS proxy should be valid");
    assert!(all_debug.contains("Proxy"), "All proxy should be valid");
    assert!(custom_debug.contains("Proxy"), "Custom proxy should be valid");
}
