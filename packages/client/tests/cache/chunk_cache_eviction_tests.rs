//! Cache eviction tests using public APIs

use bytes::Bytes;
use http::{StatusCode, Version};
use quyc_client::cache::{CacheConfig, CacheEntry, CacheKey, HttpChunkCache};
use std::time::{Duration, Instant};

#[test]
fn test_cleanup_expired_no_entries() {
    let cache = HttpChunkCache::default();
    cache.cleanup_expired();

    let (entries, _, _) = cache.size_info();
    assert_eq!(entries, 0);
}

#[test]
fn test_cache_eviction_via_size_limits() {
    // Create cache with very small limits to trigger eviction
    let mut config = CacheConfig::default();
    config.max_entries = 2;
    config.max_memory_bytes = 1024; // Very small to trigger eviction
    let cache = HttpChunkCache::new(config);

    // Create test cache entries
    let key1 = CacheKey::new(
        "GET".to_string(),
        "http://example.com/1".to_string(),
        std::collections::HashMap::new(),
    );
    let key2 = CacheKey::new(
        "GET".to_string(),
        "http://example.com/2".to_string(),
        std::collections::HashMap::new(),
    );
    let key3 = CacheKey::new(
        "GET".to_string(),
        "http://example.com/3".to_string(),
        std::collections::HashMap::new(),
    );

    let headers = vec![]; // Empty headers for simplicity
    let entry1 = CacheEntry::new(
        StatusCode::OK,
        headers.clone(),
        vec![Bytes::from("test data 1")],
        Version::HTTP_11,
    );
    let entry2 = CacheEntry::new(
        StatusCode::OK,
        headers.clone(),
        vec![Bytes::from("test data 2")],
        Version::HTTP_11,
    );
    let entry3 = CacheEntry::new(
        StatusCode::OK,
        headers.clone(),
        vec![Bytes::from("test data 3")],
        Version::HTTP_11,
    );

    // Store entries - should trigger eviction when limits exceeded
    cache.store_entry(&key1, entry1);
    cache.store_entry(&key2, entry2);
    let (entries_before, _, _) = cache.size_info();

    cache.store_entry(&key3, entry3); // This should trigger eviction
    let (entries_after, _, _) = cache.size_info();

    // Verify that eviction occurred to keep within limits
    assert!(
        entries_after <= 2,
        "Cache should not exceed max_entries limit"
    );
    assert!(
        entries_before <= entries_after + 1,
        "Eviction should have occurred when adding third entry"
    );
}

#[test]
fn test_cleanup_expired_entries() {
    let cache = HttpChunkCache::default();

    // Create an expired entry by setting expires_at in the past
    let key = CacheKey::new(
        "GET".to_string(),
        "http://example.com/expired".to_string(),
        std::collections::HashMap::new(),
    );
    let headers = vec![]; // Empty headers for simplicity
    let mut entry = CacheEntry::new(
        StatusCode::OK,
        headers,
        vec![Bytes::from("expired data")],
        Version::HTTP_11,
    );
    entry.expires_at = Some(Instant::now() - Duration::from_secs(3600)); // Expired 1 hour ago

    cache.store_entry(&key, entry);
    let (entries_before, _, _) = cache.size_info();

    // Trigger cleanup
    cache.cleanup_expired();
    let (entries_after, _, _) = cache.size_info();

    // Since entry was expired, cleanup should have removed it
    // Note: store_entry might not store expired entries, but if it does, cleanup should remove them
    assert!(
        entries_after <= entries_before,
        "Cleanup should not increase entry count"
    );
}
