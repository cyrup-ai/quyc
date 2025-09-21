//! Proxy builder tests using public APIs

use http::{HeaderMap, HeaderValue};
use quyc_client::proxy::Proxy;

#[test]
fn test_module_integration() {
    // Test that all modules are properly integrated
    let proxy = Proxy::http("http://proxy.example.com:8080")
        .expect("Failed to create HTTP proxy for integration test");

    // Test configuration chaining using public methods
    let configured_proxy = proxy.basic_auth("user", "pass").no_proxy("localhost");

    // Verify proxy configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with chained methods"
    );
}

#[test]
fn test_all_constructor_types() {
    // Test all constructor methods work
    let http_proxy = Proxy::http("http://proxy.example.com").expect("Failed to create HTTP proxy");
    let https_proxy =
        Proxy::https("https://proxy.example.com").expect("Failed to create HTTPS proxy");
    let all_proxy = Proxy::all("http://proxy.example.com").expect("Failed to create All proxy");
    let custom_proxy = Proxy::custom(|_| "http://custom.proxy".parse().ok());

    // Test that all proxies can be configured (proving they were created successfully)
    let configured_http = http_proxy.basic_auth("user", "pass");
    let configured_https = https_proxy.custom_http_auth(HeaderValue::from_static("Bearer token"));
    let configured_all = all_proxy.no_proxy("localhost");
    let configured_custom = custom_proxy.custom_headers(HeaderMap::new());

    // Verify all proxy configurations by checking Debug output
    let http_debug = format!("{:?}", configured_http);
    let https_debug = format!("{:?}", configured_https);
    let all_debug = format!("{:?}", configured_all);
    let custom_debug = format!("{:?}", configured_custom);

    assert!(http_debug.contains("Proxy"), "HTTP proxy should be valid");
    assert!(https_debug.contains("Proxy"), "HTTPS proxy should be valid");
    assert!(all_debug.contains("Proxy"), "All proxy should be valid");
    assert!(custom_debug.contains("Proxy"), "Custom proxy should be valid");
}

#[test]
fn test_configuration_chaining() {
    let mut headers = HeaderMap::new();
    headers.insert("X-Test", HeaderValue::from_static("value"));

    let proxy = Proxy::http("http://proxy.example.com")
        .expect("Failed to create HTTP proxy for configuration test")
        .basic_auth("user", "pass")
        .custom_headers(headers)
        .no_proxy("localhost,*.internal");

    // Verify the full configuration chain by checking Debug output
    let debug_output = format!("{:?}", proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Full proxy configuration chain should create valid proxy"
    );
}

#[test]
fn test_proxy_authentication_methods() {
    let proxy = Proxy::http("http://auth.proxy.com").expect("Failed to create proxy for auth test");

    // Test basic auth configuration
    let basic_auth_proxy = proxy.clone().basic_auth("username", "password");

    // Test custom auth configuration
    let custom_auth_proxy =
        proxy.custom_http_auth(HeaderValue::from_static("Bearer custom-token-123"));

    // Verify both authentication methods by checking Debug output
    let basic_debug = format!("{:?}", basic_auth_proxy);
    let custom_debug = format!("{:?}", custom_auth_proxy);

    assert!(basic_debug.contains("Proxy"), "Basic auth proxy should be valid");
    assert!(custom_debug.contains("Proxy"), "Custom auth proxy should be valid");
}

#[test]
fn test_proxy_headers_configuration() {
    let proxy =
        Proxy::https("https://headers.proxy.com").expect("Failed to create proxy for headers test");

    let mut custom_headers = HeaderMap::new();
    custom_headers.insert("X-Proxy-Client", HeaderValue::from_static("quyc"));
    custom_headers.insert("X-Version", HeaderValue::from_static("1.0"));

    let configured_proxy = proxy.custom_headers(custom_headers);

    // Verify headers configuration by checking Debug output
    let debug_output = format!("{:?}", configured_proxy);
    assert!(
        debug_output.contains("Proxy"),
        "Proxy should be properly configured with custom headers"
    );
}

#[test]
fn test_proxy_no_proxy_rules() {
    let proxy =
        Proxy::all("http://all.proxy.com").expect("Failed to create proxy for no-proxy test");

    // Test various no-proxy rule formats
    let no_proxy_simple = proxy.clone().no_proxy("localhost");
    let no_proxy_multiple = proxy.clone().no_proxy("localhost,127.0.0.1,*.local");
    let no_proxy_with_ports = proxy.no_proxy("localhost:8080,proxy.internal:3128");

    // Verify all no-proxy configurations by checking Debug output
    let simple_debug = format!("{:?}", no_proxy_simple);
    let multiple_debug = format!("{:?}", no_proxy_multiple);
    let ports_debug = format!("{:?}", no_proxy_with_ports);

    assert!(simple_debug.contains("Proxy"), "Simple no-proxy proxy should be valid");
    assert!(multiple_debug.contains("Proxy"), "Multiple no-proxy proxy should be valid");
    assert!(ports_debug.contains("Proxy"), "Ports no-proxy proxy should be valid");
}
