//! Cache middleware implementation using proper streaming design
//!
//! Implements caching middleware that operates at chunk emission points rather than
//! consuming response streams. This design preserves streaming behavior while enabling
//! response caching with proper chunk boundary preservation.

use super::{Middleware, RequestContext, ChunkProcessResult};
use crate::cache::{CacheKey, CacheEntry, GLOBAL_CACHE};
use crate::prelude::*;
use crate::http::response::types::HttpChunk;
use crate::http::response::HttpHeader;
use std::sync::RwLock;
use std::collections::HashMap;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use uuid::Uuid;
use ystream::AsyncStreamSender;

/// Emission context for allowing middleware to emit chunks directly to user streams
#[derive(Clone)]
struct EmissionContext {
    sender: AsyncStreamSender<HttpChunk, 1024>,
}

thread_local! {
    /// Thread-local emission context for cache serving during 304 responses
    static CURRENT_EMISSION_CONTEXT: RefCell<Option<EmissionContext>> = RefCell::new(None);
}

/// Set emission context for current thread (called by adapters)
pub fn set_emission_context(sender: AsyncStreamSender<HttpChunk, 1024>) {
    CURRENT_EMISSION_CONTEXT.with(|ctx| {
        *ctx.borrow_mut() = Some(EmissionContext { sender });
    });
}

/// Clear emission context for current thread (called by adapters)
pub fn clear_emission_context() {
    CURRENT_EMISSION_CONTEXT.with(|ctx| {
        *ctx.borrow_mut() = None;
    });
}

/// Cache middleware for HTTP requests/responses using streaming-friendly design
/// 
/// This middleware implementation:
/// 1. Adds cache validation headers to requests (If-None-Match, If-Modified-Since)
/// 2. Caches response chunks as they're emitted to user streams
/// 3. Preserves individual chunk boundaries for proper streaming behavior
/// 4. Uses atomic operations for thread-safe cache management
#[derive(Debug)]
pub struct CacheMiddleware {
    /// Whether caching is enabled
    enabled: bool,
    
    /// Cache instance to use (defaults to GLOBAL_CACHE if None)
    cache_instance: Option<std::sync::Arc<crate::cache::HttpChunkCache>>,
    
    /// Active cache entries being built (request_id -> partial entry)
    active_entries: RwLock<HashMap<Uuid, PartialCacheEntry>>,
}

/// Partial cache entry being built as chunks arrive
#[derive(Debug, Clone)]
struct PartialCacheEntry {
    /// Request context for cache key generation
    context: RequestContext,
    
    /// Response status code
    status: Option<http::StatusCode>,
    
    /// Response headers
    headers: Option<http::HeaderMap>,
    
    /// Accumulated body chunks (preserving boundaries)
    body_chunks: Vec<bytes::Bytes>,
    
    /// Total body size for memory limits
    total_body_size: usize,
    
    /// Whether this response should be cached
    should_cache: bool,
}

impl CacheMiddleware {
    /// Create new cache middleware
    /// 
    /// # Arguments
    /// * `enabled` - Whether caching should be enabled
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            cache_instance: None, // Use GLOBAL_CACHE
            active_entries: RwLock::new(HashMap::new()),
        }
    }
    
    /// Create cache middleware with custom cache instance
    /// 
    /// # Arguments
    /// * `cache` - Cache instance to use
    /// * `enabled` - Whether caching should be enabled
    pub fn new_with_cache(cache: std::sync::Arc<crate::cache::HttpChunkCache>, enabled: bool) -> Self {
        Self {
            enabled,
            cache_instance: Some(cache),
            active_entries: RwLock::new(HashMap::new()),
        }
    }
    
    /// Create cache middleware with caching enabled
    pub fn enabled() -> Self {
        Self::new(true)
    }
    
    /// Create cache middleware with caching disabled
    pub fn disabled() -> Self {
        Self::new(false)
    }
    
    /// Get the cache instance to use (either injected or global)
    fn cache(&self) -> &std::sync::Arc<crate::cache::HttpChunkCache> {
        self.cache_instance.as_ref().unwrap_or(&crate::cache::GLOBAL_CACHE)
    }
    
    /// Generate cache key from request context
    fn generate_cache_key(&self, context: &RequestContext) -> CacheKey {
        let cache_headers = context.cache_relevant_headers();
        let headers_map = cache_headers
            .into_iter()
            .collect::<std::collections::HashMap<String, String>>();
        
        CacheKey::new(
            context.uri.clone(),
            context.method.clone(),
            headers_map,
        )
    }
    
    /// Check if response should be cached based on headers
    fn should_cache_response(&self, status: http::StatusCode, headers: &http::HeaderMap, method: &str) -> bool {
        // RFC 9110: Only cache safe, idempotent methods by default
        let method_upper = method.to_uppercase();
        if !matches!(method_upper.as_str(), "GET" | "HEAD" | "OPTIONS") {
            tracing::debug!(
                target: "quyc::middleware::cache",
                method = method,
                "Not caching unsafe HTTP method per RFC 9110"
            );
            return false;
        }
        
        // Only cache 2XX success responses
        if !status.is_success() {
            return false;
        }
        
        // Check for explicit no-cache directives
        if let Some(cache_control) = headers.get("cache-control") {
            if let Ok(cache_control_str) = cache_control.to_str() {
                let cache_control_lower = cache_control_str.to_lowercase();
                
                // Check for no-cache, no-store, or private directives
                if cache_control_lower.contains("no-cache") 
                    || cache_control_lower.contains("no-store") 
                    || cache_control_lower.contains("private") {
                    return false;
                }
                
                // Check for max-age=0 which effectively disables caching
                if cache_control_lower.contains("max-age=0") {
                    return false;
                }
            }
        }
        
        // Check for Pragma: no-cache (HTTP/1.0 legacy)
        if let Some(pragma) = headers.get("pragma") {
            if let Ok(pragma_str) = pragma.to_str() {
                if pragma_str.to_lowercase().contains("no-cache") {
                    return false;
                }
            }
        }
        
        // Default to allowing caching for success responses
        true
    }
    
    /// Start building cache entry for a request
    fn start_cache_entry(&self, context: RequestContext, status: http::StatusCode, headers: http::HeaderMap) {
        if !self.enabled {
            return;
        }
        
        let should_cache = self.should_cache_response(status, &headers, &context.method);
        
        let entry = PartialCacheEntry {
            context: context.clone(),
            status: Some(status),
            headers: Some(headers),
            body_chunks: Vec::new(),
            total_body_size: 0,
            should_cache,
        };
        
        if let Ok(mut active) = self.active_entries.write() {
            active.insert(context.request_id, entry);
        }
    }
    
    /// Add chunk to cache entry
    fn add_chunk_to_cache(&self, request_id: Uuid, chunk_data: bytes::Bytes) {
        if !self.enabled {
            return;
        }
        
        if let Ok(mut active) = self.active_entries.write() {
            if let Some(entry) = active.get_mut(&request_id) {
                if entry.should_cache {
                    const MAX_CACHEABLE_SIZE: usize = 10 * 1024 * 1024; // 10MB limit
                    
                    if entry.total_body_size + chunk_data.len() <= MAX_CACHEABLE_SIZE {
                        entry.total_body_size += chunk_data.len();
                        entry.body_chunks.push(chunk_data);
                    } else {
                        // Disable caching for this entry if it exceeds size limit
                        entry.should_cache = false;
                        tracing::debug!(
                            target: "quyc::middleware::cache",
                            request_id = %request_id,
                            total_size = entry.total_body_size + chunk_data.len(),
                            limit = MAX_CACHEABLE_SIZE,
                            "Response exceeds cacheable size limit, skipping cache"
                        );
                    }
                }
            }
        }
    }
    
    /// Finalize and store cache entry
    fn finalize_cache_entry(&self, context: &RequestContext) {
        if !self.enabled {
            return;
        }
        
        if let Ok(mut active) = self.active_entries.write() {
            if let Some(entry) = active.remove(&context.request_id) {
                if entry.should_cache && !entry.body_chunks.is_empty() {
                    if let (Some(status), Some(headers)) = (entry.status, entry.headers) {
                        // Convert headers to our format
                        let header_vec: Vec<crate::http::response::HttpHeader> = headers
                            .iter()
                            .map(|(name, value)| {
                                crate::http::response::HttpHeader::new(name.clone(), value.clone())
                            })
                            .collect();
                        
                        // Clone body_chunks for logging before moving
                        let chunk_count = entry.body_chunks.len();
                        
                        // Create cache entry with preserved chunk boundaries
                        let cache_entry = CacheEntry::new(
                            status,
                            header_vec,
                            entry.body_chunks, // Preserves individual chunk boundaries!
                            entry.context.protocol.to_http_version(), // ✅ Correct protocol!
                        );
                        
                        // Generate cache key and store
                        let cache_key = self.generate_cache_key(&entry.context);
                        self.cache().store_entry(&cache_key, cache_entry);
                        
                        tracing::debug!(
                            target: "quyc::middleware::cache",
                            request_id = %context.request_id,
                            cache_key_url = %cache_key.url,
                            body_size = entry.total_body_size,
                            chunk_count = chunk_count,
                            "Response successfully cached with preserved chunk boundaries"
                        );
                    }
                }
            }
        }
    }
}

impl Middleware for CacheMiddleware {
    /// Process request to add cache validation headers
    fn process_request(&self, mut request: HttpRequest) -> crate::error::Result<HttpRequest> {
        if !self.enabled {
            return Ok(request);
        }
        
        // Create temporary context for cache key generation
        let temp_context = RequestContext::new(&request, crate::middleware::Protocol::Http2);
        let cache_key = self.generate_cache_key(&temp_context);
        
        // Check for existing cached response
        if let Some(cached_entry) = self.cache().get_cached_chunks(&cache_key) {
            // Add conditional validation headers for cache revalidation
            if let Some(ref etag) = cached_entry.etag {
                request = request.header("If-None-Match", etag.clone());
            }
            
            if let Some(last_modified) = cached_entry.last_modified {
                use crate::cache::http_date::httpdate;
                request = request.header("If-Modified-Since", httpdate::fmt_http_date(last_modified));
            }
        }
        
        Ok(request)
    }
    
    /// Process response chunks for caching
    fn process_chunk(&self, chunk: &HttpChunk, context: &RequestContext) -> crate::error::Result<ChunkProcessResult> {
        if !self.enabled {
            return Ok(ChunkProcessResult::Continue);
        }
        
        match chunk {
            HttpChunk::Headers(status, headers) => {
                if *status == http::StatusCode::NOT_MODIFIED {
                    // 🎯 HANDLE 304 NOT MODIFIED
                    return self.handle_304_response(context, headers);
                }
                self.start_cache_entry(context.clone(), *status, headers.clone());
                Ok(ChunkProcessResult::Continue)
            }
            HttpChunk::Data(data) => {
                self.add_chunk_to_cache(context.request_id, data.clone());
                Ok(ChunkProcessResult::Continue)
            }
            HttpChunk::End => {
                self.finalize_cache_entry(context);
                Ok(ChunkProcessResult::Continue)
            }
            HttpChunk::Error(_) => {
                // Remove failed request from active entries
                if let Ok(mut active) = self.active_entries.write() {
                    active.remove(&context.request_id);
                }
                Ok(ChunkProcessResult::Continue)
            }
            _ => {
                // Skip other chunk types (trailers, events)
                Ok(ChunkProcessResult::Continue)
            }
        }
    }
    
    /// Clean up on request completion
    fn on_request_complete(&self, context: &RequestContext, success: bool) -> crate::error::Result<()> {
        if !success {
            // Clean up failed requests
            if let Ok(mut active) = self.active_entries.write() {
                active.remove(&context.request_id);
            }
        }
        
        Ok(())
    }
}

impl CacheMiddleware {
    /// Handle 304 Not Modified response by serving cached content
    fn handle_304_response(
        &self,
        context: &RequestContext,
        headers: &http::HeaderMap,
    ) -> crate::error::Result<ChunkProcessResult> {
        let cache_key = self.generate_cache_key(context);
        
        if let Some(mut cached_entry) = GLOBAL_CACHE.get_cached_chunks(&cache_key) {
            // 📋 UPDATE CACHE METADATA FROM 304 HEADERS (RFC 7234 requirement)
            self.update_cache_from_304_headers(&mut cached_entry, headers);
            GLOBAL_CACHE.store_entry(&cache_key, cached_entry.clone());
            
            // 🚀 EMIT CACHED CHUNKS DIRECTLY TO USER STREAM
            self.emit_cached_response_to_user(cached_entry, context);
            
            // ✋ SUPPRESS ORIGINAL 304 CHUNKS
            return Ok(ChunkProcessResult::Suppress);
        }
        
        // Cache miss - shouldn't happen with proper implementation
        tracing::warn!(
            target: "quyc::middleware::cache",
            request_id = %context.request_id,
            "Received 304 but no cached entry found"
        );
        Ok(ChunkProcessResult::Continue)
    }
    
    /// Update cache metadata from 304 response headers per RFC 7234
    fn update_cache_from_304_headers(
        &self,
        cached_entry: &mut CacheEntry,
        response_headers: &http::HeaderMap,
    ) {
        // Update cache-control directives
        if let Some(cache_control) = response_headers.get("cache-control") {
            // Update expiration from new max-age
            if let Some(new_expires) = Self::parse_cache_control_expires(cache_control) {
                cached_entry.expires_at = Some(new_expires);
            }
        }
        
        // Update ETag if provided
        if let Some(etag) = response_headers.get("etag") {
            if let Ok(etag_str) = etag.to_str() {
                cached_entry.etag = Some(etag_str.to_string());
            }
        }
        
        // Update Last-Modified if provided
        if let Some(last_modified) = response_headers.get("last-modified") {
            if let Ok(lm_str) = last_modified.to_str() {
                use crate::cache::http_date::httpdate;
                if let Ok(lm_time) = httpdate::parse_http_date(lm_str) {
                    cached_entry.last_modified = Some(lm_time);
                }
            }
        }
        
        // Update other cacheable headers from 304 response
        for (name, value) in response_headers {
            match name.as_str() {
                "date" | "expires" | "vary" | "server" => {
                    // Replace corresponding header in cached entry
                    cached_entry.headers.retain(|h| h.name != *name);
                    cached_entry.headers.push(HttpHeader::new(name.clone(), value.clone()));
                }
                _ => {} // Don't update other headers
            }
        }
        
        cached_entry.record_hit(); // Record successful validation
    }
    
    /// Parse cache-control expires from header value
    fn parse_cache_control_expires(cache_control: &http::HeaderValue) -> Option<Instant> {
        if let Ok(cache_control_str) = cache_control.to_str() {
            for directive in cache_control_str.split(',') {
                let directive = directive.trim();
                if directive.starts_with("max-age=") {
                    if let Ok(seconds) = directive[8..].parse::<u64>() {
                        return Some(Instant::now() + Duration::from_secs(seconds));
                    }
                }
            }
        }
        None
    }
    
    /// Emit cached response chunks directly to user stream
    fn emit_cached_response_to_user(
        &self,
        cached_entry: CacheEntry,
        context: &RequestContext,
    ) {
        // Get the sender from the adapter's emission context
        CURRENT_EMISSION_CONTEXT.with(|ctx| {
            if let Some(emission_context) = ctx.borrow().clone() {
                // Emit headers chunk
                let headers_chunk = HttpChunk::Headers(
                    cached_entry.status,
                    cached_entry.headers_as_map(),
                );
                let _ = emission_context.sender.try_send(headers_chunk);
                
                // Emit each body chunk individually (preserving boundaries!)
                for chunk_data in cached_entry.body_chunks {
                    let data_chunk = HttpChunk::Data(chunk_data);
                    let _ = emission_context.sender.try_send(data_chunk);
                }
                
                // Emit end chunk
                let _ = emission_context.sender.try_send(HttpChunk::End);
                
                tracing::info!(
                    target: "quyc::middleware::cache",
                    request_id = %context.request_id,
                    cache_key = %self.generate_cache_key(context).url,
                    "304 Not Modified handled - served cached content to user"
                );
            }
        });
    }
}