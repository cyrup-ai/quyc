//! Cache entry management with TTL and validation support
//!
//! Provides `CacheEntry` for storing HTTP responses with metadata like
//! expiration times, `ETags`, and hit tracking for LRU eviction.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use bytes::Bytes;
use http::{StatusCode, Version};

use crate::http::response::HttpHeader;
use crate::cache::http_date::httpdate;

/// Cached response entry with metadata - stores individual chunks to preserve boundaries
#[derive(Debug)]
pub struct CacheEntry {
    /// Cached response status
    pub status: StatusCode,
    /// Cached response headers (collected from headers stream)
    pub headers: Vec<HttpHeader>,
    /// Cached body chunks preserving original boundaries for streaming compatibility
    pub body_chunks: Vec<Bytes>,
    /// HTTP version
    pub version: Version,
    /// Cache creation timestamp
    pub created_at: Instant,
    /// Last access timestamp
    pub last_accessed: Instant,
    /// Cache expiration time (from Cache-Control headers)
    pub expires_at: Option<Instant>,
    /// `ETag` for validation
    pub etag: Option<String>,
    /// Last-Modified timestamp for validation
    pub last_modified: Option<SystemTime>,
    /// Hit count for LRU tracking
    pub hit_count: AtomicU64,
    /// Size in bytes for memory management (sum of all chunks)
    pub size_bytes: u64,
}

impl CacheEntry {
    /// Create new cache entry from individual chunks (streaming-first compatible)
    /// 
    /// This method preserves chunk boundaries for `JSONPath` compatibility
    pub fn new(
        status: StatusCode,
        headers: Vec<HttpHeader>,
        body_chunks: Vec<Bytes>,
        version: Version,
    ) -> Self {
        let now = Instant::now();
        
        let etag = headers
            .iter()
            .find(|h| h.name.as_str().eq_ignore_ascii_case("etag"))
            .and_then(|h| h.value.to_str().ok())
            .map(std::string::ToString::to_string);

        let last_modified = headers
            .iter()
            .find(|h| h.name.as_str().eq_ignore_ascii_case("last-modified"))
            .and_then(|h| h.value.to_str().ok())
            .and_then(|s| httpdate::parse_http_date(s).ok());

        // Calculate expiration based on Cache-Control or Expires headers
        // Convert headers to HeaderMap for parse_expires function
        let mut header_map = http::HeaderMap::new();
        for header in &headers {
            header_map.insert(header.name.clone(), header.value.clone());
        }
        let expires_at = Self::parse_expires(&header_map);

        // Calculate total size from individual chunks
        let size_bytes = body_chunks.iter().map(|chunk| chunk.len() as u64).sum::<u64>()
            + headers.len() as u64 * 64; // Estimate header overhead

        Self {
            status,
            headers,
            body_chunks,
            version,
            created_at: now,
            last_accessed: now,
            expires_at,
            etag,
            last_modified,
            hit_count: AtomicU64::new(0),
            size_bytes,
        }
    }

    /// Parse expiration time from response headers
    /// Returns Some(instant) for cacheable responses, None for non-cacheable
    fn parse_expires(headers: &http::HeaderMap) -> Option<Instant> {
        // Check for explicit no-cache directives first
        if let Some(cache_control) = headers.get("cache-control") {
            if let Some(cache_control_str) = cache_control.to_str().ok() {
                let cache_control_lower = cache_control_str.to_lowercase();
                
                // RFC 9111: no-cache, no-store, private = don't cache
                if cache_control_lower.contains("no-cache") 
                    || cache_control_lower.contains("no-store") 
                    || cache_control_lower.contains("private") {
                    return None;
                }
                
                // Check for max-age directive
                if let Some(max_age) = Self::parse_max_age(cache_control_str) {
                    if max_age == 0 {
                        return None; // max-age=0 means don't cache
                    }
                    return Some(Instant::now() + Duration::from_secs(max_age));
                }
            }
        }

        // Fall back to Expires header
        if let Some(expires) = headers.get("expires")
            && let Some(expires_str) = expires.to_str().ok()
            && let Ok(expires_time) = httpdate::parse_http_date(expires_str)
        {
            let duration_since_unix = expires_time.duration_since(UNIX_EPOCH).ok()?;
            let now_since_unix = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;

            if duration_since_unix > now_since_unix {
                let ttl = duration_since_unix - now_since_unix;
                return Some(Instant::now() + ttl);
            } else {
                return None; // Expired in the past = don't cache
            }
        }

        // RFC 9111: No explicit caching headers = don't cache
        None
    }

    /// Parse max-age value from Cache-Control header
    fn parse_max_age(cache_control: &str) -> Option<u64> {
        for directive in cache_control.split(',') {
            let directive = directive.trim();
            if directive.starts_with("max-age=")
                && let Ok(seconds) = directive[8..].parse::<u64>() {
                    return Some(seconds);
                }
        }
        None
    }

    /// Check if cache entry is expired
    pub fn is_expired(&self) -> bool {
        self.expires_at
            .is_some_and(|expires| Instant::now() > expires)
    }

    /// Check if entry can be validated with conditional request
    pub fn can_validate(&self) -> bool {
        self.etag.is_some() || self.last_modified.is_some()
    }

    /// Record cache hit and update access time
    pub fn record_hit(&mut self) {
        self.last_accessed = Instant::now();
        self.hit_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Get hit count
    pub fn hits(&self) -> u64 {
        self.hit_count.load(Ordering::Relaxed)
    }

    /// Calculate age of this cache entry
    pub fn age(&self) -> Duration {
        self.created_at.elapsed()
    }

    /// Convert headers to HeaderMap for HttpChunk compatibility
    pub fn headers_as_map(&self) -> http::HeaderMap {
        let mut header_map = http::HeaderMap::new();
        for header in &self.headers {
            header_map.insert(header.name.clone(), header.value.clone());
        }
        header_map
    }
}

impl Clone for CacheEntry {
    fn clone(&self) -> Self {
        Self {
            status: self.status,
            headers: self.headers.clone(),
            body_chunks: self.body_chunks.clone(),
            version: self.version,
            created_at: self.created_at,
            last_accessed: self.last_accessed,
            expires_at: self.expires_at,
            etag: self.etag.clone(),
            last_modified: self.last_modified,
            hit_count: AtomicU64::new(self.hit_count.load(Ordering::Relaxed)),
            size_bytes: self.size_bytes,
        }
    }
}
