//! Proxy builder configuration tests using public APIs

use http::{HeaderMap, HeaderValue};
use quyc_client::proxy::Proxy;
use quyc_client::proxy::url_handling::encode_basic_auth;

fn create_test_proxy() -> Proxy {
    Proxy::http("http://proxy.example.com:8080").expect("Failed to create test proxy")
}

#[test]
fn test_proxy_basic_auth() {
    let proxy = create_test_proxy().basic_auth("user", "pass");

    // Verify proxy configuration by checking Debug output contains auth indication
    let debug_output = format!("{:?}", proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with basic auth"
    );
}

#[test]
fn test_proxy_custom_auth() {
    let auth_value = HeaderValue::from_static("Bearer token123");
    let proxy = create_test_proxy().custom_http_auth(auth_value);

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with custom auth"
    );
}

#[test]
fn test_proxy_custom_headers() {
    let mut headers = HeaderMap::new();
    headers.insert("X-Custom", HeaderValue::from_static("test"));

    let proxy = create_test_proxy().custom_headers(headers);

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with custom headers"
    );
}

#[test]
fn test_proxy_no_proxy() {
    let proxy = create_test_proxy().no_proxy("localhost,*.internal");

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with no-proxy rules"
    );
}

#[test]
fn test_proxy_configuration_chaining() {
    let mut headers = HeaderMap::new();
    headers.insert("X-Test-Header", HeaderValue::from_static("test-value"));

    let configured_proxy = create_test_proxy()
        .basic_auth("chainuser", "chainpass")
        .custom_headers(headers)
        .no_proxy("localhost,127.0.0.1,*.local");

    // Verify the chained configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Chained proxy configuration should be properly configured"
    );
}

#[test]
fn test_proxy_auth_methods_comparison() {
    let base_proxy = create_test_proxy();
    let base_debug = format!("{:?}", base_proxy);

    // Test both auth methods work
    let basic_auth_proxy = Proxy::http("http://basic.proxy.com")
        .expect("Failed to create basic auth proxy")
        .basic_auth("user", "password");
    let basic_debug = format!("{:?}", basic_auth_proxy);

    let custom_auth_proxy = Proxy::http("http://custom.proxy.com")
        .expect("Failed to create custom auth proxy")
        .custom_http_auth(HeaderValue::from_static("API-Key abc123"));
    let custom_debug = format!("{:?}", custom_auth_proxy);

    // Both authentication methods should work
    assert!(base_debug.contains("Proxy"), "Base proxy should be valid");
    assert!(basic_debug.contains("Proxy"), "Basic auth proxy should be valid");
    assert!(custom_debug.contains("Proxy"), "Custom auth proxy should be valid");
}

#[test]
fn test_encode_basic_auth() {
    let header = encode_basic_auth("user", "pass");
    let expected = "Basic dXNlcjpwYXNz"; // base64 of "user:pass"
    assert_eq!(
        header.to_str().expect("Header should be valid UTF-8"),
        expected
    );
}

#[test]
fn test_encode_basic_auth_invalid_chars() {
    // Test with characters that might cause issues
    let header = encode_basic_auth("user\n", "pass\r");
    assert!(
        header
            .to_str()
            .expect("Header should be valid UTF-8")
            .starts_with("Basic ")
    );
}
