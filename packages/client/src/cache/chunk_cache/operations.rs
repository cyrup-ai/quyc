//! Cache operations for get, put, and validation
//!
//! Core caching operations with HTTP semantics, cache-control handling,
//! and conditional request validation using zero-allocation patterns.

use std::{collections::HashMap, sync::atomic::Ordering};

use super::super::{cache_entry::CacheEntry, cache_key::CacheKey, http_date::httpdate};
use super::core::HttpChunkCache;
use crate::prelude::*;

impl HttpChunkCache {
    /// Get cached chunks if available and valid (replaces get method)
    pub fn get_cached_chunks(&self, key: &CacheKey) -> Option<CacheEntry> {
        let hash_key = key.hash_key();

        if let Some(entry_ref) = self.entries.get(&hash_key) {
            let mut entry = entry_ref.value().clone();

            // Check if expired
            if entry.is_expired() {
                // Remove expired entry
                self.entries.remove(&hash_key);
                self.stats.misses.fetch_add(1, Ordering::Relaxed);
                self.entry_count.fetch_sub(1, Ordering::Relaxed);
                self.memory_usage
                    .fetch_sub(entry.size_bytes, Ordering::Relaxed);
                return None;
            }

            // Record hit and update access time
            entry.record_hit();
            self.stats.hits.fetch_add(1, Ordering::Relaxed);

            // Update entry in cache with new access time
            self.entries.insert(hash_key, entry.clone());

            // Return entry for chunk-by-chunk serving
            Some(entry)
        } else {
            self.stats.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    /// Serve cached chunks while preserving boundaries (replaces `entry_to_response`)
    pub fn serve_cached_chunks(
        &self, 
        key: &CacheKey,
        context: crate::middleware::core::RequestContext,
        middleware_stack: Option<std::sync::Arc<crate::middleware::stack::MiddlewareStack>>,
    ) -> Option<ystream::AsyncStream<crate::http::response::HttpChunk, 1024>> {
        use ystream::AsyncStream;
        use crate::http::response::HttpChunk;
        
        let hash_key = key.hash_key();
        
        if let Some(entry_ref) = self.entries.get(&hash_key) {
            let entry = entry_ref.value().clone();
            
            // Check expiration
            if entry.is_expired() {
                self.entries.remove(&hash_key);
                return None;
            }
            
            // Record hit
            self.stats.hits.fetch_add(1, Ordering::Relaxed);
            
            // ✅ SERVE CHUNKS INDIVIDUALLY - PRESERVING BOUNDARIES!
            Some(AsyncStream::with_channel(move |sender| {
                // Emit headers chunk (same as live response)
                let headers_chunk = HttpChunk::Headers(
                    entry.status,
                    entry.headers_as_map(),
                );
                
                if let Some(ref middleware) = middleware_stack {
                    let _ = middleware.process_chunk(&headers_chunk, &context);
                }
                ystream::emit!(sender, headers_chunk);
                
                // ✅ EMIT EACH BODY CHUNK INDIVIDUALLY (preserving boundaries!)
                for chunk_data in entry.body_chunks {
                    let data_chunk = HttpChunk::Data(chunk_data);
                    
                    if let Some(ref middleware) = middleware_stack {
                        let _ = middleware.process_chunk(&data_chunk, &context);
                    }
                    ystream::emit!(sender, data_chunk);
                }
                
                // Emit end chunk
                let end_chunk = HttpChunk::End;
                if let Some(ref middleware) = middleware_stack {
                    let _ = middleware.process_chunk(&end_chunk, &context);
                }
                ystream::emit!(sender, end_chunk);
            }))
        } else {
            self.stats.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }


    /// Check if response should be cached
    pub fn should_cache(&self, response: &HttpResponse) -> bool {
        // Don't cache error responses
        if response.is_error() {
            return false;
        }
        
        // Check for explicit no-cache directives
        if let Some(cache_control) = response.header("cache-control") {
            let cache_control_str = cache_control.to_str().unwrap_or("");
            let cache_control_lower = cache_control_str.to_lowercase();
            
            // Check for no-cache, no-store, or private directives
            if cache_control_lower.contains("no-cache") 
                || cache_control_lower.contains("no-store") 
                || cache_control_lower.contains("private") {
                tracing::debug!(
                    target: "quyc::cache::chunk_cache",
                    cache_control = cache_control_str,
                    "Response marked as not cacheable by Cache-Control header"
                );
                return false;
            }
            
            // Check for max-age=0 which effectively disables caching
            if cache_control_lower.contains("max-age=0") {
                tracing::debug!(
                    target: "quyc::cache::chunk_cache", 
                    "Response has max-age=0, not caching"
                );
                return false;
            }
        }
        
        // Check for Pragma: no-cache (HTTP/1.0 legacy)
        if let Some(pragma) = response.header("pragma")
            && pragma.to_str().unwrap_or("").to_lowercase().contains("no-cache")
        {
            tracing::debug!(
                target: "quyc::cache::chunk_cache",
                "Response has Pragma: no-cache, not caching"
            );
            return false;
        }
        
        // Default to allowing caching for success responses
        true
    }

    /// Check if entry exists and get validation headers
    pub fn get_validation_headers(&self, key: &CacheKey) -> Option<HashMap<String, String>> {
        let hash_key = key.hash_key();

        if let Some(entry_ref) = self.entries.get(&hash_key) {
            let entry = entry_ref.value();
            let mut headers = HashMap::new();

            if let Some(etag) = &entry.etag {
                headers.insert("If-None-Match".to_string(), etag.clone());
            }

            if let Some(last_modified) = entry.last_modified {
                headers.insert(
                    "If-Modified-Since".to_string(),
                    httpdate::fmt_http_date(last_modified),
                );
            }

            if headers.is_empty() {
                None
            } else {
                self.stats.validations.fetch_add(1, Ordering::Relaxed);
                Some(headers)
            }
        } else {
            None
        }
    }

    /// Store cache entry directly in `SkipMap` with proper memory accounting
    #[allow(clippy::needless_pass_by_value)] // Entry is consumed and stored, ownership transfer is intentional
    pub fn store_entry(&self, key: &CacheKey, entry: CacheEntry) {
        if self.config.max_entries == 0 {
            return; // Caching disabled
        }

        // RFC 9111 Compliance: Only cache responses with explicit expiration
        if entry.expires_at.is_none() {
            tracing::debug!(
                target: "quyc::cache::chunk_cache",
                "Response has no explicit expiration headers, not caching per RFC 9111"
            );
            return;
        }

        let hash_key = key.hash_key();
        
        // Check if entry already exists (for memory accounting)
        let had_existing = self.entries.contains_key(&hash_key);
        let old_size = if had_existing {
            self.entries
                .get(&hash_key)
                .map_or(0, |e| e.value().size_bytes)
        } else {
            0
        };
        
        // Store the cache entry directly in SkipMap
        self.entries.insert(hash_key, entry.clone());
        
        // Update memory and entry counters
        if had_existing {
            // Replaced existing entry - adjust memory usage
            self.memory_usage.fetch_add(entry.size_bytes, Ordering::Relaxed);
            self.memory_usage.fetch_sub(old_size, Ordering::Relaxed);
        } else {
            // New entry
            self.entry_count.fetch_add(1, Ordering::Relaxed);
            self.memory_usage.fetch_add(entry.size_bytes, Ordering::Relaxed);
        }
        
        // Check if cache exceeds limits and evict if necessary
        let current_memory = self.memory_usage.load(Ordering::Relaxed);
        let entry_count_raw = self.entry_count.load(Ordering::Relaxed);
        let current_entries = usize::try_from(entry_count_raw).unwrap_or_else(|_| {
            tracing::warn!("Entry count {} exceeds usize::MAX during limit check", entry_count_raw);
            usize::MAX
        });
        
        if current_memory >= self.config.max_memory_bytes || current_entries >= self.config.max_entries {
            let evicted = self.evict_lru_entries();
            tracing::debug!(
                target: "quyc::cache::chunk_cache",
                evicted_entries = evicted,
                current_memory = current_memory,
                max_memory = self.config.max_memory_bytes,
                current_entries = current_entries,
                max_entries = self.config.max_entries,
                "Evicted LRU entries due to cache limit exceeded"
            );
        }
    }

}
