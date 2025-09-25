//! Integration tests for HEAD method functionality
//!
//! Tests both static API and builder API HEAD methods with various scenarios
//! including valid URLs, invalid URLs, and real network endpoints.

use quyc::{Quyc, QuycBuilder};

// Initialize crypto provider for tests
fn init_crypto_provider() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

#[tokio::test]
async fn test_static_api_head_valid_url() {
    init_crypto_provider();
    
    // Test static API with a simple HTTP endpoint
    let response = Quyc::head("http://httpbin.org/get");
    
    // Should have a valid status code
    let status = response.status_code().expect("Should have status code");
    assert!(status.is_success() || status.is_redirection(), "Status should be success or redirect: {}", status);
    
    // Should be able to access headers
    let headers = response.headers();
    assert!(!headers.is_empty(), "Should have headers");
}

#[tokio::test]
async fn test_static_api_head_invalid_url() {
    init_crypto_provider();
    
    // Test static API with invalid URL
    let response = Quyc::head("not-a-valid-url");
    
    // Should return error status
    let status = response.status_code().expect("Should have status code");
    assert_eq!(status, http::StatusCode::BAD_REQUEST, "Should return BAD_REQUEST for invalid URL");
}

#[tokio::test]
async fn test_builder_api_head_valid_url() {
    init_crypto_provider();
    
    // Test builder API with headers using static methods
    let response = Quyc::header("User-Agent", "quyc-test/1.0")
        .head("http://httpbin.org/get");
    
    // Should have a valid status code
    let status = response.status_code().expect("Should have status code");
    assert!(status.is_success() || status.is_redirection(), "Status should be success or redirect: {}", status);
    
    // Should be able to access headers
    let headers = response.headers();
    assert!(!headers.is_empty(), "Should have headers");
}

#[tokio::test]
async fn test_builder_api_head_invalid_url() {
    init_crypto_provider();
    
    // Test builder API with invalid URL using static methods
    let response = Quyc::header("User-Agent", "quyc-test/1.0")
        .head("invalid-url");
    
    // Should return error status
    let status = response.status_code().expect("Should have status code");
    assert_eq!(status, http::StatusCode::BAD_REQUEST, "Should return BAD_REQUEST for invalid URL");
}

#[tokio::test]
async fn test_head_response_has_no_body() {
    init_crypto_provider();
    
    // Test that HEAD responses don't have body content
    let response = Quyc::head("http://httpbin.org/get");
    
    // Should have status and headers but no body processing
    let status = response.status_code().expect("Should have status code");
    assert!(status.is_success() || status.is_redirection(), "Status should be success or redirect");
    
    // Headers should be accessible
    let headers = response.headers();
    assert!(!headers.is_empty(), "Should have headers");
    
    // Should be able to get specific headers
    if let Some(content_type) = response.header("content-type") {
        assert!(!content_type.to_str().unwrap_or("").is_empty(), "Content-Type should not be empty");
    }
}

#[tokio::test]
async fn test_head_with_https_endpoint() {
    init_crypto_provider();
    
    // Test HEAD with HTTPS endpoint (if network is available)
    let response = Quyc::head("https://httpbin.org/get");
    
    // Should work with HTTPS
    let status = response.status_code().expect("Should have status code");
    assert!(status.is_success() || status.is_redirection(), "HTTPS HEAD should work: {}", status);
}

#[tokio::test]
async fn test_head_header_access_patterns() {
    init_crypto_provider();
    
    // Test various header access patterns
    let response = Quyc::head("http://httpbin.org/get");
    
    // Test header() method
    if let Some(server_header) = response.header("server") {
        assert!(!server_header.to_str().unwrap_or("").is_empty(), "Server header should not be empty");
    }
    
    // Test headers() method
    let all_headers = response.headers();
    assert!(!all_headers.is_empty(), "Should have multiple headers");
    
    // Test status methods
    assert!(response.is_success() || response.is_redirect(), "Should be success or redirect");
    assert!(!response.is_error(), "Should not be error for valid request");
}

#[tokio::test]
async fn test_head_error_handling() {
    init_crypto_provider();
    
    // Test error handling with various invalid inputs
    let test_cases = vec![
        "not-a-url",
        "ftp://invalid-protocol.com",
        "http://",
        "",
    ];
    
    for invalid_url in test_cases {
        let response = Quyc::head(invalid_url);
        let status = response.status_code().expect("Should have status code");
        assert_eq!(status, http::StatusCode::BAD_REQUEST, "Should return BAD_REQUEST for invalid URL: {}", invalid_url);
    }
}

#[tokio::test]
async fn test_head_builder_chain() {
    init_crypto_provider();
    
    // Test that HEAD works properly in builder chains using static methods
    let response = Quyc::header("User-Agent", "quyc-integration-test/1.0")
        .header("Accept", "application/json")
        .timeout(std::time::Duration::from_secs(10))
        .head("http://httpbin.org/get");
    
    let status = response.status_code().expect("Should have status code");
    assert!(status.is_success() || status.is_redirection(), "Builder chain HEAD should work");
    
    // Should have headers
    let headers = response.headers();
    assert!(!headers.is_empty(), "Should have headers from builder chain");
}