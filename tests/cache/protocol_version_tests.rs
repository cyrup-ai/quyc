//! Tests for protocol version handling in cache entries
//!
//! Verifies that HTTP/2 and HTTP/3 responses are cached with correct protocol versions.

use quyc_client::middleware::{RequestContext, Protocol};
use quyc_client::cache::{CacheEntry, CacheKey};
use quyc_client::http::response::HttpHeader;
use quyc_client::HttpRequest;
use http::{Method, StatusCode, Version};
use bytes::Bytes;
use url::Url;

#[test]
fn test_protocol_to_http_version_conversion() {
    assert_eq!(Protocol::Http2.to_http_version(), Version::HTTP_2);
    assert_eq!(Protocol::Http3.to_http_version(), Version::HTTP_3);
}

#[tokio::test]
async fn test_protocol_version_stored_correctly() {
    // Create test request
    let url = Url::parse("https://example.com/test").unwrap();
    let request = HttpRequest::new(Method::GET, url, None, None, None);
    
    // Test HTTP/2 context
    let h2_context = RequestContext::new(&request, Protocol::Http2);
    let h2_entry = create_test_cache_entry(&h2_context);
    assert_eq!(h2_entry.version, Version::HTTP_2);
    
    // Test HTTP/3 context  
    let h3_context = RequestContext::new(&request, Protocol::Http3);
    let h3_entry = create_test_cache_entry(&h3_context);
    assert_eq!(h3_entry.version, Version::HTTP_3);
}

/// Helper function to create cache entry with correct protocol version
fn create_test_cache_entry(context: &RequestContext) -> CacheEntry {
    let status = StatusCode::OK;
    let headers = vec![
        HttpHeader::new(
            http::header::CONTENT_TYPE.clone(),
            http::HeaderValue::from_static("application/json")
        )
    ];
    let body_chunks = vec![Bytes::from("test response")];
    let version = context.protocol.to_http_version();
    
    CacheEntry::new(status, headers, body_chunks, version)
}

#[tokio::test]
async fn test_protocol_specific_cache_entries() {
    // Create identical requests but with different protocols
    let url = Url::parse("https://example.com/api/data").unwrap();
    let request = HttpRequest::new(Method::GET, url, None, None, None);
    
    let h2_context = RequestContext::new(&request, Protocol::Http2);
    let h3_context = RequestContext::new(&request, Protocol::Http3);
    
    // Create cache entries
    let h2_entry = create_test_cache_entry(&h2_context);
    let h3_entry = create_test_cache_entry(&h3_context);
    
    // Verify they have different protocol versions
    assert_eq!(h2_entry.version, Version::HTTP_2);
    assert_eq!(h3_entry.version, Version::HTTP_3);
    
    // Verify other properties are the same (same request, different protocol)
    assert_eq!(h2_entry.status, h3_entry.status);
    assert_eq!(h2_entry.body_chunks, h3_entry.body_chunks);
}