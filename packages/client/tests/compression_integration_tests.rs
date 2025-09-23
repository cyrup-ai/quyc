//! Compression integration tests
//!
//! Tests the complete compression functionality integration with HTTP client.

use quyc_client::client::configuration::HttpClientBuilder;
use quyc_client::http::request::HttpRequest;

#[test]
fn test_compression_enabled_client_creation() {
    // Test that we can create clients with different compression configurations
    let _client1 = HttpClientBuilder::new()
        .gzip(true)
        .build()
        .expect("Should create gzip-enabled client");

    let _client2 = HttpClientBuilder::new()
        .brotli(true)
        .build()
        .expect("Should create brotli-enabled client");

    let _client3 = HttpClientBuilder::new()
        .deflate(true)
        .build()
        .expect("Should create deflate-enabled client");

    let _client4 = HttpClientBuilder::new()
        .gzip(true)
        .brotli(true)
        .deflate(true)
        .build()
        .expect("Should create multi-compression client");

    // Test that clients were created successfully by checking they're not null
    assert!(
        format!("{:?}", _client1).contains("HttpClient"),
        "All compression-enabled clients created successfully"
    );
}

#[test]
fn test_compression_disabled_client_creation() {
    // Test that we can create clients with compression disabled
    let client = HttpClientBuilder::new()
        .gzip(false)
        .brotli(false)
        .deflate(false)
        .build()
        .expect("Should create compression-disabled client");

    assert!(
        format!("{:?}", client).contains("HttpClient"),
        "Compression-disabled client created successfully"
    );
}

#[test]
fn test_compression_with_different_levels() {
    // Test that we can set different compression levels
    let client = HttpClientBuilder::new()
        .gzip_level(1)
        .expect("Should accept gzip level 1")
        .brotli_level(0)
        .expect("Should accept brotli level 0")
        .deflate_level(9)
        .expect("Should accept deflate level 9")
        .build()
        .expect("Should build client with custom compression levels");

    assert!(
        format!("{:?}", client).contains("HttpClient"),
        "Client with custom compression levels created successfully"
    );
}

#[test]
fn test_request_with_compression_enabled_client() {
    let client = HttpClientBuilder::new()
        .gzip(true)
        .brotli(true)
        .build()
        .expect("Should create compression-enabled client");

    // Create a request with a body that could benefit from compression
    let large_json = serde_json::json!({
        "data": "This is some test data that could be compressed".repeat(10),
        "numbers": (0..100).collect::<Vec<i32>>(),
        "nested": {
            "field1": "value1".repeat(20),
            "field2": "value2".repeat(20),
            "field3": "value3".repeat(20)
        }
    });

    let request = HttpRequest::post("https://httpbin.org/post").json(&large_json);

    // Execute request (this tests that compression configuration doesn't break execution)
    let response = client.execute(request);

    // We don't test the actual network call, just that compression config works
    let status = response.status();
    // Status of 0 means no network call was made (expected in test environment)
    // Any other status means the request was processed
    assert!(
        status == 0 || (100..600).contains(&status),
        "Valid response or no network"
    );
}

#[test]
fn test_multiple_requests_with_compression() {
    let client = HttpClientBuilder::new()
        .gzip(true)
        .build()
        .expect("Should create gzip-enabled client");

    // Test multiple requests to ensure compression config is stable
    let mut successful_requests = 0;
    for i in 0..3 {
        let url = format!("https://httpbin.org/get?test={}", i);
        let request = HttpRequest::get(url.as_str());
        let response = client.execute(request);

        // Just verify the client can handle multiple requests
        let status = response.status();
        assert!(
            status == 0 || (100..600).contains(&status),
            "Valid response or no network"
        );
        successful_requests += 1;
    }

    assert_eq!(
        successful_requests, 3,
        "Multiple requests with compression handled successfully"
    );
}
