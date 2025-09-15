//! Cache integration with HTTP client and global cache instance
//!
//! Provides global cache instance and cache-aware streaming functions
//! for seamless integration with the HTTP client.

use std::collections::HashMap;

use ystream::AsyncStream;

use super::{cache_key::CacheKey, response_cache::ResponseCache};
use crate::prelude::*;

/// Cache size limit (50MB)
const MAX_CACHE_SIZE: usize = 50 * 1024 * 1024;

/// Global cache instance for use across the HTTP client
pub static GLOBAL_CACHE: std::sync::LazyLock<ResponseCache> = std::sync::LazyLock::new(ResponseCache::default);

/// Forwarding channel structure for cache integration
struct ForwardingChannels {
    headers: (ystream::AsyncStreamSender<crate::http::response::HttpHeader, 256>, AsyncStream<crate::http::response::HttpHeader, 256>),
    body: (ystream::AsyncStreamSender<crate::http::response::HttpBodyChunk, 1024>, AsyncStream<crate::http::response::HttpBodyChunk, 1024>),
    trailers: (ystream::AsyncStreamSender<crate::http::response::HttpHeader, 64>, AsyncStream<crate::http::response::HttpHeader, 64>),
}

/// Creates forwarding channels for concurrent stream processing
fn create_forwarding_channels() -> ForwardingChannels {
    let headers = AsyncStream::<crate::http::response::HttpHeader, 256>::channel();
    let body = AsyncStream::<crate::http::response::HttpBodyChunk, 1024>::channel();
    let trailers = AsyncStream::<crate::http::response::HttpHeader, 64>::channel();
    
    ForwardingChannels { headers, body, trailers }
}

/// Processes streams in background for caching while forwarding to client
fn process_and_cache_streams(
    headers_stream: AsyncStream<crate::http::response::HttpHeader, 256>,
    body_stream: AsyncStream<crate::http::response::HttpBodyChunk, 1024>,
    trailers_stream: AsyncStream<crate::http::response::HttpHeader, 64>,
    cache_key: CacheKey,
    headers_tx: ystream::AsyncStreamSender<crate::http::response::HttpHeader, 256>,
    body_tx: ystream::AsyncStreamSender<crate::http::response::HttpBodyChunk, 1024>,
    trailers_tx: ystream::AsyncStreamSender<crate::http::response::HttpHeader, 64>,
) {
    ystream::spawn_task(move || {
        let mut cached_headers = Vec::new();
        let mut cached_trailers = Vec::new();
        let mut total_size = 0usize;
        
        // Process headers - forward and cache simultaneously
        for header in headers_stream {
            cached_headers.push(header.clone());
            ystream::emit!(headers_tx, header);
        }
        
        // Process body - forward and cache with size limits and timeout
        let start_time = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(30); // Configurable timeout
        let mut cached_body_chunks = Vec::new();

        for body_chunk in body_stream {
            // PROVEN PATTERN: Timeout check from h3/strategy/processing/body_preparation.rs:126
            if start_time.elapsed() > timeout {
                tracing::warn!(
                    target: "quyc::cache::integration",
                    elapsed_ms = start_time.elapsed().as_millis(),
                    timeout_ms = timeout.as_millis(),
                    "Cache body processing timeout exceeded"
                );
                break;
            }
            
            let chunk_size = body_chunk.data.len();
            total_size += chunk_size;
            ystream::emit!(body_tx, body_chunk.clone());
            
            // Store chunks with size limits (pattern from tls/crl_cache.rs)
            if total_size <= MAX_CACHE_SIZE {
                // Preserve individual chunks for JSONPath compatibility
                cached_body_chunks.push(body_chunk.data.clone());
            } else {
                tracing::debug!(
                    target: "quyc::cache::integration",
                    total_size = total_size,
                    limit = MAX_CACHE_SIZE,
                    "Response exceeds cache size limit, content truncated"
                );
                break;
            }
        }
        
        // Process trailers - forward and cache
        for trailer in trailers_stream {
            cached_trailers.push(trailer.clone());
            ystream::emit!(trailers_tx, trailer);
        }
        
        // Cache the response if within size limits - preserve individual chunks
        if total_size > 0 && total_size <= MAX_CACHE_SIZE {
            cache_response_data_with_chunks(cache_key, cached_headers, cached_body_chunks, cached_trailers, total_size);
        }
    });
}

/// Caches response data with individual chunks preserved
fn cache_response_data_with_chunks(
    cache_key: CacheKey,
    headers: Vec<crate::http::response::HttpHeader>,
    body_chunks: Vec<bytes::Bytes>, // Individual chunks preserved for JSONPath compatibility
    _trailers: Vec<crate::http::response::HttpHeader>,
    _total_size: usize,
) {
    ystream::spawn_task(move || {
        // Create cache entry directly (no async needed) - preserve individual chunks
        let status = http::StatusCode::OK; // Default, should be extracted properly
        let cache_entry = super::CacheEntry::new(status, headers, body_chunks, http::Version::HTTP_11);
        let stored_response = crate::HttpResponse::from_cache_entry(&cache_entry);
        GLOBAL_CACHE.put(&cache_key, &stored_response);

        tracing::debug!(
            target: "quyc::cache::integration",
            cache_key = %cache_key.url,
            chunk_count = cache_entry.body_chunks.len(),
            "Response cached with individual chunks preserved for JSONPath compatibility"
        );
    });
}

/// Cache-aware HTTP stream that checks cache before making requests using `AsyncStream`
pub fn cached_stream<F>(cache_key: CacheKey, operation: F) -> AsyncStream<HttpResponse, 1024>
where
    F: Fn() -> AsyncStream<HttpResponse, 1024> + Send + Sync + 'static,
{
    AsyncStream::with_channel(move |sender| {
        // Check cache first
        if let Some(cached_response) = GLOBAL_CACHE.get(&cache_key) {
            ystream::emit!(sender, cached_response);
            return;
        }

        // Cache miss - execute operation stream
        let operation_stream = operation();
        for response in operation_stream {
            if response.is_error() {
                ystream::emit!(sender, response);
            } else {
                let response_stream_id = response.stream_id;
                let response_version = response.version;
                let (headers_stream, body_stream, trailers_stream) = response.into_streams();
                
                // Create forwarding channels
                let channels = create_forwarding_channels();
                
                // Process streams in background with concurrent caching and forwarding
                process_and_cache_streams(
                    headers_stream, 
                    body_stream, 
                    trailers_stream, 
                    cache_key.clone(),
                    channels.headers.0,
                    channels.body.0,
                    channels.trailers.0,
                );
                
                // Create forwarded response from streaming channels  
                let forwarded_response = crate::HttpResponse::new(
                    channels.headers.1,
                    channels.body.1,
                    channels.trailers.1,
                    response_version,
                    response_stream_id,
                );
                
                ystream::emit!(sender, forwarded_response);
            }
        }
    })
}

/// Helper to create conditional request headers for cache validation
#[must_use] 
pub fn conditional_headers_for_key(cache_key: &CacheKey) -> HashMap<String, String> {
    GLOBAL_CACHE
        .get_validation_headers(cache_key)
        .unwrap_or_default()
}
