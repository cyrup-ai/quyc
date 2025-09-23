//! Core middleware traits and request context
//!
//! Defines the fundamental Middleware trait for cross-cutting concerns like caching,
//! authentication, logging, and metrics. Provides `RequestContext` for correlating
//! chunks back to their originating requests.

use crate::http::response::types::HttpChunk;
use crate::prelude::*;
use std::collections::HashMap;
use std::time::Instant;

/// Result of processing a chunk in middleware
///
/// Indicates whether the chunk should be emitted to the user stream or suppressed
/// because the middleware handled it (e.g., serving cached content for 304 responses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkProcessResult {
    /// Continue normal processing - emit chunk to user
    Continue,
    /// Suppress this chunk - don't emit to user (middleware handled it)
    Suppress,
}

/// Middleware trait for cross-cutting request/response processing
///
/// Middleware operates at two key inflection points:
/// 1. Request processing - modify requests before execution
/// 2. Chunk processing - process response chunks as they're emitted to user streams
///
/// This design allows middleware to:
/// - Add authentication headers, cache validation headers, etc.
/// - Cache, log, transform, or analyze response chunks as they flow
/// - Maintain correlation between chunks and original requests
/// - Operate on owned data without consuming user streams
pub trait Middleware: Send + Sync {
    /// Process and potentially modify request before execution
    ///
    /// Called once per request before HTTP protocol execution.
    /// Can modify headers, body, URL, method, etc.
    ///
    /// # Arguments
    /// * `request` - The HTTP request to process
    ///
    /// # Returns
    /// * `Ok(HttpRequest)` - Modified request to continue processing
    /// * `Err(HttpError)` - Error to abort request processing
    ///
    /// # Errors
    /// Returns `HttpError` if request processing fails and should be aborted
    fn process_request(&self, request: HttpRequest) -> crate::error::Result<HttpRequest> {
        Ok(request) // Default: pass through unchanged
    }

    /// Process each chunk as it flows through the response stream
    ///
    /// Called for every chunk emitted to user stream at protocol adapter level.
    /// Chunks are fully hydrated and owned at this point - no borrowing issues.
    /// Perfect for caching, logging, metrics, transformation, etc.
    ///
    /// # Arguments
    /// * `chunk` - The response chunk being emitted
    /// * `context` - Request context for correlation
    ///
    /// # Returns
    /// * `Ok(ChunkProcessResult::Continue)` - Continue processing, emit chunk to user
    /// * `Ok(ChunkProcessResult::Suppress)` - Suppress chunk, middleware handled it
    /// * `Err(HttpError)` - Log error but continue (non-fatal)
    ///
    /// # Errors
    /// Returns `HttpError` for non-fatal errors that should be logged but not stop processing
    fn process_chunk(
        &self,
        chunk: &HttpChunk,
        context: &RequestContext,
    ) -> crate::error::Result<ChunkProcessResult> {
        let _ = (chunk, context); // Suppress unused warnings
        Ok(ChunkProcessResult::Continue) // Default: pass through unchanged
    }

    /// Optional: Called when request processing begins
    ///
    /// Useful for initializing per-request state, starting timers, etc.
    ///
    /// # Errors
    /// Returns `HttpError` if request initialization fails
    fn on_request_start(&self, context: &RequestContext) -> crate::error::Result<()> {
        let _ = context; // Suppress unused warnings
        Ok(())
    }

    /// Optional: Called when response processing completes
    ///
    /// Useful for cleanup, final metrics, logging completion, etc.
    ///
    /// # Arguments
    /// * `context` - Request context for correlation
    /// * `success` - Whether request completed successfully
    ///
    /// # Errors
    /// Returns `HttpError` if cleanup operations fail
    fn on_request_complete(
        &self,
        context: &RequestContext,
        success: bool,
    ) -> crate::error::Result<()> {
        let _ = (context, success); // Suppress unused warnings
        Ok(())
    }
}

/// Context information about the current request for middleware correlation
///
/// Provides all necessary information to correlate response chunks back to their
/// originating request. Used by middleware for caching, logging, and metrics.
#[derive(Debug, Clone)]
pub struct RequestContext {
    /// Unique request ID for tracking across middleware and logging
    pub request_id: uuid::Uuid,

    /// HTTP method (GET, POST, etc.)
    pub method: String,

    /// Full request URI
    pub uri: String,

    /// Request headers as key-value pairs (for cache key generation)
    pub headers: Vec<(String, String)>,

    /// When request processing started (for timing metrics)
    pub start_time: Instant,

    /// Protocol being used (HTTP/2 or HTTP/3)
    pub protocol: Protocol,

    /// Optional user-defined tags for request tracking
    pub tags: HashMap<String, String>,
}

/// HTTP protocol being used for this request
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// HTTP/2 over TCP with TLS
    Http2,
    /// HTTP/3 over QUIC
    Http3,
}

impl Protocol {
    /// Convert Protocol enum to `http::Version` for cache entries
    ///
    /// Maps internal protocol representation to standard HTTP version constants
    /// for proper cache metadata storage and protocol tracking.
    #[must_use]
    pub fn to_http_version(&self) -> http::Version {
        match self {
            Protocol::Http2 => http::Version::HTTP_2,
            Protocol::Http3 => http::Version::HTTP_3,
        }
    }
}

impl RequestContext {
    /// Create new request context from HTTP request and protocol
    ///
    /// # Arguments
    /// * `request` - The HTTP request being processed
    /// * `protocol` - The protocol being used (HTTP/2 or HTTP/3)
    pub fn new(request: &HttpRequest, protocol: Protocol) -> Self {
        Self {
            request_id: uuid::Uuid::new_v4(),
            method: request.method().to_string(),
            uri: request.uri().clone(),
            headers: request
                .headers()
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
                .collect(),
            start_time: Instant::now(),
            protocol,
            tags: HashMap::new(),
        }
    }

    /// Get elapsed time since request started
    #[must_use]
    pub fn elapsed(&self) -> std::time::Duration {
        self.start_time.elapsed()
    }

    /// Add a user-defined tag for request tracking
    ///
    /// # Arguments
    /// * `key` - Tag key
    /// * `value` - Tag value
    pub fn add_tag(&mut self, key: String, value: String) {
        self.tags.insert(key, value);
    }

    /// Get tag value by key
    #[must_use]
    pub fn get_tag(&self, key: &str) -> Option<&String> {
        self.tags.get(key)
    }

    /// Get all headers that affect caching (for cache key generation)
    ///
    /// Returns headers that should be included in cache key calculation:
    /// - accept, accept-language, accept-encoding (content negotiation)
    /// - authorization (user-specific content)
    #[must_use]
    pub fn cache_relevant_headers(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .filter(|(name, _)| {
                matches!(
                    name.to_lowercase().as_str(),
                    "accept" | "accept-language" | "accept-encoding" | "authorization"
                )
            })
            .cloned()
            .collect()
    }
}

impl std::fmt::Display for Protocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Protocol::Http2 => write!(f, "HTTP/2"),
            Protocol::Http3 => write!(f, "HTTP/3"),
        }
    }
}
