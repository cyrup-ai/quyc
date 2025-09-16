//! RFC 9111 HTTP Caching Compliance Tests
//!
//! Tests to ensure the cache implementation respects HTTP caching standards
//! and only caches responses with explicit caching directives.

use std::time::Duration;
use http::{StatusCode, Version, HeaderValue, HeaderName};
use bytes::Bytes;
use std::sync::Arc;
use std::collections::HashMap;
use quyc_client::cache::{CacheEntry, cache_key::CacheKey, HttpChunkCache, CacheConfig};
use quyc_client::http::response::HttpHeader;

fn create_test_cache_key() -> CacheKey {
    CacheKey::new(
        "http://example.com/test".to_string(),
        "GET".to_string(),
        HashMap::new()
    )
}

fn create_test_cache() -> Arc<HttpChunkCache> {
    Arc::new(HttpChunkCache::new(CacheConfig {
        auto_cleanup: false, // Prevent background task spawning in test context
        ..CacheConfig::default()
    }))
}

fn create_header(name: &str, value: &str) -> HttpHeader {
    HttpHeader {
        name: HeaderName::try_from(name).unwrap(),
        value: HeaderValue::try_from(value).unwrap(),
        timestamp: std::time::Instant::now(),
    }
}

#[test]
fn test_no_cache_control_not_cached() {
    let test_cache = create_test_cache();
    
    // Response with no Cache-Control or Expires headers
    let headers = vec![];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time per RFC 9111
    assert!(entry.expires_at.is_none(), "Entry without caching headers should not have expiration");

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry without explicit caching headers should not be stored"
    );
}

#[test]
fn test_no_cache_directive_not_cached() {
    let test_cache = create_test_cache();
    
    let headers = vec![create_header("cache-control", "no-cache")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time
    assert!(
        entry.expires_at.is_none(),
        "Entry with no-cache directive should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with no-cache directive should not be stored"
    );
}

#[test]
fn test_no_store_directive_not_cached() {
    let test_cache = create_test_cache();
    
    let headers = vec![create_header("cache-control", "no-store")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time
    assert!(
        entry.expires_at.is_none(),
        "Entry with no-store directive should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with no-store directive should not be stored"
    );
}

#[test]
fn test_private_directive_not_cached() {
    let test_cache = create_test_cache();
    
    let headers = vec![create_header("cache-control", "private")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time
    assert!(
        entry.expires_at.is_none(),
        "Entry with private directive should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with private directive should not be stored"
    );
}

#[test]
fn test_max_age_zero_not_cached() {
    let test_cache = create_test_cache();
    
    let headers = vec![create_header("cache-control", "max-age=0")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time
    assert!(
        entry.expires_at.is_none(),
        "Entry with max-age=0 should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with max-age=0 should not be stored"
    );
}

#[test]
fn test_valid_max_age_is_cached() {
    let test_cache = create_test_cache();
    
    let headers = vec![create_header("cache-control", "max-age=3600")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should have expiration time
    assert!(
        entry.expires_at.is_some(),
        "Entry with valid max-age should have expiration"
    );

    // Verify expiration is approximately 1 hour from now
    let expected_expiry = std::time::Instant::now() + Duration::from_secs(3600);
    let actual_expiry = entry.expires_at.unwrap();
    let diff = if actual_expiry > expected_expiry {
        actual_expiry - expected_expiry
    } else {
        expected_expiry - actual_expiry
    };
    assert!(
        diff < Duration::from_secs(5),
        "Expiry time should be within 5 seconds of expected"
    );

    // Should be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it was actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_some(),
        "Entry with valid max-age should be stored"
    );

    // Note: Cleanup handled by cache eviction policies
}

#[test]
fn test_valid_expires_header_is_cached() {
    let test_cache = create_test_cache();
    
    // Use a far future date in proper HTTP date format
    let expires_value = "Wed, 21 Oct 2099 07:28:00 GMT"; // Far future date

    let headers = vec![create_header("expires", expires_value)];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should have expiration time
    assert!(
        entry.expires_at.is_some(),
        "Entry with valid Expires header should have expiration"
    );

    // Should be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it was actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_some(),
        "Entry with valid Expires header should be stored"
    );

    // Note: Cleanup handled by cache eviction policies
}

#[test]
fn test_expired_expires_header_not_cached() {
    let test_cache = create_test_cache();
    
    // Create past timestamp
    let expires_value = "Wed, 21 Oct 2020 07:28:00 GMT"; // Past date

    let headers = vec![create_header("expires", &expires_value)];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time (expired in past)
    assert!(
        entry.expires_at.is_none(),
        "Entry with expired Expires header should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with expired Expires header should not be stored"
    );
}

#[test]
fn test_combined_directives_no_cache_wins() {
    let test_cache = create_test_cache();
    
    // Test that no-cache directive takes precedence over max-age
    let headers = vec![create_header("cache-control", "no-cache, max-age=3600")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time (no-cache wins)
    assert!(
        entry.expires_at.is_none(),
        "Entry with no-cache directive should not have expiration even with max-age"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with no-cache directive should not be stored even with max-age"
    );
}

#[test]
fn test_case_insensitive_directives() {
    let test_cache = create_test_cache();
    
    // Test that cache-control parsing is case-insensitive
    let headers = vec![create_header("cache-control", "NO-CACHE")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should not have expiration time
    assert!(
        entry.expires_at.is_none(),
        "Entry with NO-CACHE (uppercase) directive should not have expiration"
    );

    // Should not be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it wasn't actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_none(),
        "Entry with NO-CACHE (uppercase) directive should not be stored"
    );
}

#[test]
fn test_multiple_cache_control_directives() {
    let test_cache = create_test_cache();
    
    // Test parsing multiple comma-separated directives
    let headers = vec![create_header("cache-control", "public, max-age=1800, must-revalidate")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should have expiration time (30 minutes)
    assert!(
        entry.expires_at.is_some(),
        "Entry with valid max-age in multiple directives should have expiration"
    );

    // Verify expiration is approximately 30 minutes from now
    let expected_expiry = std::time::Instant::now() + Duration::from_secs(1800);
    let actual_expiry = entry.expires_at.unwrap();
    let diff = if actual_expiry > expected_expiry {
        actual_expiry - expected_expiry
    } else {
        expected_expiry - actual_expiry
    };
    assert!(
        diff < Duration::from_secs(5),
        "Expiry time should be within 5 seconds of expected"
    );

    // Should be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it was actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_some(),
        "Entry with valid max-age should be stored"
    );

    // Note: Cleanup handled by cache eviction policies
}

#[test]
fn test_whitespace_handling_in_directives() {
    let test_cache = create_test_cache();
    
    // Test that whitespace around directives is handled correctly
    let headers = vec![create_header("cache-control", " max-age=600 , public ")];
    let entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("test body")],
        Version::HTTP_2,
    );

    // Should have expiration time (10 minutes)
    assert!(
        entry.expires_at.is_some(),
        "Entry with max-age and whitespace should have expiration"
    );

    // Verify expiration is approximately 10 minutes from now
    let expected_expiry = std::time::Instant::now() + Duration::from_secs(600);
    let actual_expiry = entry.expires_at.unwrap();
    let diff = if actual_expiry > expected_expiry {
        actual_expiry - expected_expiry
    } else {
        expected_expiry - actual_expiry
    };
    assert!(
        diff < Duration::from_secs(5),
        "Expiry time should be within 5 seconds of expected"
    );

    // Should be stored in cache
    let key = create_test_cache_key();
    test_cache.store_entry(&key, entry);

    // Verify it was actually stored
    assert!(
        test_cache.get_cached_chunks(&key).is_some(),
        "Entry with valid max-age should be stored"
    );

    // Note: Cleanup handled by cache eviction policies
}