//! Core `HttpResponse` methods and functionality
//!
//! This module contains the main implementation methods for `HttpResponse`,
//! including status handling, header access, body collection, and caching.

use std::sync::atomic::Ordering;

use http::{HeaderValue, StatusCode, Version};
use ystream::AsyncStream;

use super::types::{HttpBodyChunk, HttpHeader, HttpResponse, ResponseSource};

impl HttpResponse {
    /// Create a new `HttpResponse` with the given component streams
    #[must_use]
    pub fn new(
        headers_stream: AsyncStream<HttpHeader, 256>,
        body_stream: AsyncStream<HttpBodyChunk, 1024>,
        trailers_stream: AsyncStream<HttpHeader, 64>,
        version: Version,
        stream_id: u64,
    ) -> Self {
        Self::with_source(
            headers_stream,
            body_stream,
            trailers_stream,
            version,
            stream_id,
            ResponseSource::Error("Not initialized".to_string()),
        )
    }

    /// Create a new `HttpResponse` with the given component streams and response source
    #[must_use]
    pub fn with_source(
        headers_stream: AsyncStream<HttpHeader, 256>,
        body_stream: AsyncStream<HttpBodyChunk, 1024>,
        trailers_stream: AsyncStream<HttpHeader, 64>,
        version: Version,
        stream_id: u64,
        response_source: ResponseSource,
    ) -> Self {
        use std::sync::RwLock;
        use std::sync::atomic::AtomicU16;

        Self {
            status: AtomicU16::new(0),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version,
            stream_id,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source,
        }
    }

    /// Get status code (0 if not yet received) - lock-free, zero-cost
    #[inline]
    pub fn status(&self) -> u16 {
        self.status.load(Ordering::Acquire)
    }

    /// Get `StatusCode` if available
    #[inline]
    pub fn status_code(&self) -> Option<StatusCode> {
        match self.status() {
            0 => None,
            code => StatusCode::from_u16(code).ok(),
        }
    }

    /// Set status (called by protocol layers only)
    #[inline]
    pub(crate) fn set_status(&self, status: StatusCode) {
        self.status.store(status.as_u16(), Ordering::Release);
    }

    /// Get HTTP version
    #[inline]
    pub fn version(&self) -> Version {
        self.version
    }

    /// Check methods - zero-cost, lock-free
    #[inline]
    pub fn is_success(&self) -> bool {
        self.status_code().is_some_and(|s| s.is_success())
    }

    #[inline]
    pub fn is_error(&self) -> bool {
        self.status_code()
            .is_some_and(|s| s.is_client_error() || s.is_server_error())
    }

    #[inline]
    pub fn is_redirect(&self) -> bool {
        self.status_code().is_some_and(|s| s.is_redirection())
    }

    /// Get a specific header value by name
    pub fn header(&self, name: &str) -> Option<HeaderValue> {
        // Check cached headers if available
        if let Ok(cache) = self.cached_headers.read()
            && let Some(ref headers) = *cache
        {
            // Search through cached headers for matching name (case-insensitive)
            for http_header in headers {
                if http_header.name.as_str().eq_ignore_ascii_case(name) {
                    return Some(http_header.value.clone());
                }
            }
        }

        // No cached headers available or header not found
        // For streaming responses, user should call collect_and_cache_headers() first
        tracing::debug!(
            target: "quyc::http::response",
            header_name = name,
            "Header requested but not found in cache - use collect_and_cache_headers() for streaming responses"
        );
        None
    }

    /// Get headers stream for streaming access
    pub fn headers_stream(&self) -> &AsyncStream<HttpHeader, 256> {
        &self.headers_internal
    }

    /// Get body stream for streaming access
    pub fn body_stream(&self) -> &AsyncStream<HttpBodyChunk, 1024> {
        &self.body_internal
    }

    /// Get trailers stream for streaming access
    pub fn trailers_stream(&self) -> &AsyncStream<HttpHeader, 64> {
        &self.trailers_internal
    }

    /// Collect and cache all headers from the headers stream
    ///
    /// In streaming-first architecture, headers should be accessed via `headers_stream()`.
    /// This method exists for backward compatibility but doesn't materialize.
    ///
    /// # Errors
    /// Returns an error indicating streaming-first architecture doesn't support this pattern.
    pub fn collect_and_cache_headers(
        &self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // Check if headers are already cached
        if let Ok(cache) = self.cached_headers.read()
            && cache.is_some()
        {
            return Ok(()); // Headers already cached
        }

        // Collect headers from the stream
        let mut collected_headers = Vec::new();
        let backoff = crossbeam_utils::Backoff::new();
        let start_time = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(5); // Longer timeout for async header processing

        // Use blocking pattern to collect available headers
        loop {
            if let Some(header) = self.headers_internal.try_next() {
                collected_headers.push(header);
                backoff.reset();
                continue;
            }

            // Check timeout
            if start_time.elapsed() > timeout {
                break;
            }

            // Use backoff pattern
            if backoff.is_completed() {
                std::thread::sleep(std::time::Duration::from_millis(1));
                backoff.reset();
            } else {
                backoff.snooze();
            }
        }

        // Cache the collected headers
        if !collected_headers.is_empty()
            && let Ok(mut cache) = self.cached_headers.write()
        {
            *cache = Some(collected_headers);
        }

        Ok(())
    }

    /// Get content type header value
    pub fn content_type(&self) -> Option<String> {
        self.header("content-type")
            .and_then(|v| v.to_str().ok().map(std::string::ToString::to_string))
    }

    /// Get content length if available
    pub fn content_length(&self) -> Option<usize> {
        self.header("content-length")
            .and_then(|v| v.to_str().ok().map(std::string::ToString::to_string))
            .and_then(|s| s.parse().ok())
    }

    /// Consume the response and return its body stream
    ///
    /// This consumes the `HttpResponse` and returns ownership of the body stream
    /// for streaming transformations.
    pub fn into_body_stream(self) -> AsyncStream<HttpBodyChunk, 1024> {
        self.body_internal
    }

    /// Consume the response and return all its streams
    ///
    /// This consumes the `HttpResponse` and returns ownership of all internal streams.
    pub fn into_streams(
        self,
    ) -> (
        AsyncStream<HttpHeader, 256>,
        AsyncStream<HttpBodyChunk, 1024>,
        AsyncStream<HttpHeader, 64>,
    ) {
        (
            self.headers_internal,
            self.body_internal,
            self.trailers_internal,
        )
    }

    /// Extract `ETag` header value - returns cached value from first frame
    #[inline]
    pub fn etag(&self) -> Option<&str> {
        self.cached_etag.get().map(std::string::String::as_str)
    }

    /// Extract Last-Modified header value - returns cached value from first frame  
    #[inline]
    pub fn last_modified(&self) -> Option<&str> {
        self.cached_last_modified
            .get()
            .map(std::string::String::as_str)
    }

    /// Set cached etag value (called by protocol layer on first frame)
    #[inline]
    #[allow(dead_code)]
    pub(crate) fn set_cached_etag(&self, etag: String) {
        // Intentionally ignore set result - may already be set
        drop(self.cached_etag.set(etag));
    }

    /// Set cached last-modified value (called by protocol layer on first frame)
    #[inline]
    #[allow(dead_code)]
    pub(crate) fn set_cached_last_modified(&self, last_modified: String) {
        // Intentionally ignore set result - may already be set
        drop(self.cached_last_modified.set(last_modified));
    }

    /// Collect headers (alias for backward compatibility)
    ///
    /// # Errors
    /// Returns an error if header collection fails or if there are issues
    /// accessing the cached headers from the underlying stream.
    pub fn collect_headers(
        &self,
    ) -> Result<Vec<HttpHeader>, Box<dyn std::error::Error + Send + Sync>> {
        self.collect_and_cache_headers()?;

        if let Ok(cache) = self.cached_headers.read()
            && let Some(ref headers) = *cache
        {
            return Ok(headers.clone());
        }

        Ok(Vec::new())
    }

    /// Get all headers collected so far (for backward compatibility)
    pub fn headers(&self) -> Vec<HttpHeader> {
        // Try to collect and cache headers first
        let _ = self.collect_and_cache_headers();

        // Check cached headers
        if let Ok(cache) = self.cached_headers.read()
            && let Some(ref headers) = *cache
        {
            return headers.clone();
        }

        // Use response_source to provide better diagnostic information
        match &self.response_source {
            super::types::ResponseSource::Cached { headers, .. } => {
                // Convert cached headers format if available
                tracing::debug!(
                    target: "quyc::http::response",
                    header_count = headers.len(),
                    "Using cached headers from ResponseSource::Cached"
                );
            }
            super::types::ResponseSource::Stream(_) => {
                tracing::debug!(
                    target: "quyc::http::response",
                    "Headers requested from stream source - use headers_stream() for streaming access"
                );
            }
            super::types::ResponseSource::Error(err) => {
                tracing::warn!(
                    target: "quyc::http::response",
                    error = err,
                    "Headers requested from error source"
                );
            }
        }

        Vec::new()
    }

    /// Create `HttpResponse` from cached entry with streaming boundaries preserved
    ///
    /// This method is critical for `JSONPath` compatibility - it recreates the original
    /// chunk boundaries that `JSONPath` needs for incremental processing.
    pub fn from_cache_entry(entry: &crate::cache::CacheEntry) -> Self {
        // Create streams that emit cached data with original boundaries preserved
        let (headers_tx, headers_stream) = AsyncStream::<HttpHeader, 256>::channel();
        let (body_tx, body_stream) = AsyncStream::<HttpBodyChunk, 1024>::channel();
        let (_trailers_tx, trailers_stream) = AsyncStream::<HttpHeader, 64>::channel();

        let headers = entry.headers.clone();
        let body_chunks = entry.body_chunks.clone();

        // Emit data in background task to avoid blocking
        ystream::spawn_task(move || {
            // Emit cached headers
            for header in headers {
                ystream::emit!(headers_tx, header);
            }

            // CRITICAL: Emit body chunks with original boundaries preserved
            // This ensures JSONPath gets the same streaming pattern as live responses
            let mut offset = 0u64;
            for (index, chunk_data) in body_chunks.iter().enumerate() {
                let is_final = index == body_chunks.len() - 1;
                let body_chunk = HttpBodyChunk::new(chunk_data.clone(), offset, is_final);
                offset += chunk_data.len() as u64;
                ystream::emit!(body_tx, body_chunk);
            }

            // No trailers from cache currently
            // (could be extended if trailer caching is needed)
        });

        // Convert cached headers to the format expected by ResponseSource::Cached
        let cached_headers: Vec<(String, String)> = entry
            .headers
            .iter()
            .map(|h| {
                (
                    h.name.to_string(),
                    h.value.to_str().unwrap_or("").to_string(),
                )
            })
            .collect();

        // Convert body chunks to a single body vector for ResponseSource::Cached
        let cached_body: Vec<u8> = entry
            .body_chunks
            .iter()
            .flat_map(|chunk| chunk.iter())
            .copied()
            .collect();

        // Create HttpResponse with the cached status and proper response source
        let response = Self::with_source(
            headers_stream,
            body_stream,
            trailers_stream,
            entry.version,
            0, // No specific stream ID for cached responses
            ResponseSource::Cached {
                headers: cached_headers,
                body: cached_body,
            },
        );

        // Set the cached status
        response.set_status(entry.status);

        response
    }
}
