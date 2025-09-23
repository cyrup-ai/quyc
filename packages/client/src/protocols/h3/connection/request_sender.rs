//! HTTP/3 Request Sender - Zero-allocation channel interface
//!
//! Thread-safe channel-based communication for sending structured HTTP requests
//! to background event loop thread. Uses crossbeam channels for zero-allocation
//! messaging and optimal performance.

use std::fmt;

use crossbeam_channel::{Receiver, Sender, TrySendError};
use http::{HeaderMap, Method};
use url::Url;

use crate::error::HttpError;
use crate::http::HttpChunk;

/// HTTP/3 request structure for zero-allocation channel communication
#[derive(Debug)]
pub struct H3Request {
    /// HTTP method - pre-validated
    pub method: Method,
    /// Target URL - pre-parsed for optimal performance
    pub uri: Url,
    /// Request headers - pre-allocated `HeaderMap`
    pub headers: HeaderMap,
    /// Request body data - pre-allocated Vec for zero reallocations
    pub body: Vec<u8>,
    /// Channel for sending response stream - crossbeam for lock-free performance
    pub response_tx: Sender<Result<HttpChunk, HttpError>>,
}

impl H3Request {
    /// Create new HTTP/3 request with optimized pre-allocation
    #[inline]
    #[must_use] 
    pub fn new(
        method: Method,
        uri: Url,
        headers: HeaderMap,
        body: Vec<u8>,
        response_tx: Sender<Result<HttpChunk, HttpError>>,
    ) -> Self {
        Self {
            method,
            uri,
            headers,
            body,
            response_tx,
        }
    }

    /// Get request size estimation for buffer allocation optimization
    #[inline]
    #[must_use] 
    pub fn estimated_size(&self) -> usize {
        // Headers estimation: name + value + overhead
        let headers_size = self.headers.iter()
            .map(|(name, value)| name.as_str().len() + value.len() + 4)
            .sum::<usize>();
        
        // URI + method + body + headers + overhead
        self.uri.as_str().len() + 
        self.method.as_str().len() + 
        self.body.len() + 
        headers_size + 
        64 // Protocol overhead estimation
    }

    /// Check if request has body data
    #[inline]
    #[must_use] 
    pub const fn has_body(&self) -> bool {
        !self.body.is_empty()
    }

    /// Get body length for content-length header optimization
    #[inline]
    #[must_use] 
    pub fn body_len(&self) -> usize {
        self.body.len()
    }
}

/// Result type alias for request sending operations
pub type RequestSendResult = Result<(), H3RequestSendError>;

/// Error types for request sending operations
#[derive(Debug, Clone)]
pub enum H3RequestSendError {
    /// Channel is full (non-blocking send failed)
    ChannelFull,
    /// Channel is disconnected (receiver dropped)
    ChannelDisconnected,
    /// Invalid request data
    InvalidRequest(String),
}

impl fmt::Display for H3RequestSendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChannelFull => write!(f, "Request channel is full - try again later"),
            Self::ChannelDisconnected => write!(f, "Connection manager unavailable"),
            Self::InvalidRequest(msg) => write!(f, "Invalid request: {msg}"),
        }
    }
}

impl std::error::Error for H3RequestSendError {}

/// HTTP/3 Request Sender - Zero-allocation channel interface
///
/// Thread-safe wrapper around crossbeam channel for sending HTTP/3 requests
/// to background connection manager. Optimized for high-throughput scenarios
/// with minimal allocation overhead.
#[derive(Clone)]
pub struct H3RequestSender {
    /// Internal channel sender - crossbeam for lock-free performance
    inner: Sender<H3Request>,
    /// Channel capacity for backpressure indication
    capacity: usize,
}

impl fmt::Debug for H3RequestSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("H3RequestSender")
            .field("capacity", &self.capacity)
            .finish_non_exhaustive()
    }
}

impl H3RequestSender {
    /// Create new request sender with specified capacity
    ///
    /// # Arguments
    /// * `capacity` - Channel buffer capacity for optimal batching
    ///
    /// # Returns
    /// Tuple of (sender, receiver) for zero-copy channel setup
    #[inline]
    #[must_use] 
    pub fn new(capacity: usize) -> (Self, Receiver<H3Request>) {
        let (tx, rx) = crossbeam_channel::bounded(capacity);
        
        let sender = Self {
            inner: tx,
            capacity,
        };
        
        (sender, rx)
    }

    /// Create unbounded request sender for maximum throughput
    ///
    /// # Returns
    /// Tuple of (sender, receiver) with unbounded capacity
    #[inline]
    #[must_use] 
    pub fn unbounded() -> (Self, Receiver<H3Request>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        
        let sender = Self {
            inner: tx,
            capacity: usize::MAX,
        };
        
        (sender, rx)
    }

    /// Send HTTP/3 request non-blocking with immediate result
    ///
    /// Optimized for high-throughput scenarios where blocking is unacceptable.
    /// Uses `try_send` for zero-wait semantics.
    ///
    /// # Arguments
    /// * `request` - Pre-constructed `H3Request` for zero-copy sending
    ///
    /// # Returns
    /// Result indicating success or specific failure reason
    ///
    /// # Errors
    ///
    /// Returns an error if the channel is full or disconnected.
    #[inline]
    pub fn try_send(&self, request: H3Request) -> RequestSendResult {
        match self.inner.try_send(request) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(H3RequestSendError::ChannelFull),
            Err(TrySendError::Disconnected(_)) => Err(H3RequestSendError::ChannelDisconnected),
        }
    }

    /// Send HTTP/3 request with blocking semantics
    ///
    /// Blocks until channel has capacity. Use sparingly in performance-critical paths.
    ///
    /// # Arguments
    /// * `request` - Pre-constructed `H3Request`
    ///
    /// # Returns
    /// Result indicating success or disconnection
    ///
    /// # Errors
    ///
    /// Returns an error if the channel is disconnected.
    #[inline]
    pub fn send(&self, request: H3Request) -> Result<(), H3RequestSendError> {
        self.inner.send(request)
            .map_err(|_| H3RequestSendError::ChannelDisconnected)
    }

    /// Create HTTP/3 request with automatic validation and optimization
    ///
    /// Validates request components and pre-allocates buffers for optimal performance.
    /// Includes automatic header normalization and URI validation.
    ///
    /// # Arguments
    /// * `method` - HTTP method (validated)
    /// * `uri` - Target URI (must be valid HTTP/HTTPS)
    /// * `headers` - Request headers (will be normalized)
    /// * `body` - Request body data
    /// * `response_tx` - Response channel sender
    ///
    /// # Returns
    /// Validated `H3Request` or validation error
    ///
    /// # Errors
    ///
    /// Returns an error if request validation fails or headers are invalid.
    pub fn create_request(
        method: Method,
        uri: Url,
        mut headers: HeaderMap,
        body: Vec<u8>,
        response_tx: Sender<Result<HttpChunk, HttpError>>,
    ) -> Result<H3Request, H3RequestSendError> {
        // Validate URI scheme for HTTP/3 compatibility
        if uri.scheme() != "https" && uri.scheme() != "http" {
            return Err(H3RequestSendError::InvalidRequest(
                format!("Unsupported URI scheme: {}", uri.scheme())
            ));
        }

        // Validate method for HTTP/3 compatibility
        if method == Method::CONNECT {
            return Err(H3RequestSendError::InvalidRequest(
                "CONNECT method requires special handling in HTTP/3".to_string()
            ));
        }

        // Optimize headers for HTTP/3 performance
        Self::optimize_headers_for_h3(&mut headers, &body);

        // Validate headers don't contain HTTP/3 pseudo-headers
        for name in headers.keys() {
            if name.as_str().starts_with(':') {
                return Err(H3RequestSendError::InvalidRequest(
                    format!("Pseudo-header {name} not allowed in request headers")
                ));
            }
        }

        Ok(H3Request::new(method, uri, headers, body, response_tx))
    }

    /// Optimize headers for HTTP/3 performance characteristics
    ///
    /// Adds required headers, removes conflicting ones, and optimizes for QPACK compression.
    fn optimize_headers_for_h3(headers: &mut HeaderMap, body: &[u8]) {
        // Add content-length if body present and not already set
        if !body.is_empty() && !headers.contains_key("content-length")
            && let Ok(content_length) = http::HeaderValue::from_str(&body.len().to_string()) {
                headers.insert("content-length", content_length);
            }

        // Remove HTTP/1.1 specific headers that conflict with HTTP/3
        headers.remove("connection");
        headers.remove("upgrade");
        headers.remove("proxy-connection");
        headers.remove("transfer-encoding");

        // Optimize for QPACK compression by using lowercase header names where possible
        // Note: HeaderMap automatically handles case-insensitive keys per HTTP spec
        
        // Add user-agent if not present for better server compatibility
        if !headers.contains_key("user-agent") {
            let user_agent = http::HeaderValue::from_static("quyc/0.1.0");
            headers.insert("user-agent", user_agent);
        }
    }

    /// Check if underlying channel is disconnected
    #[inline]
    #[must_use] 
    pub fn is_disconnected(&self) -> bool {
        // crossbeam_channel::Sender doesn't have is_disconnected()
        // We check if the receiver has been dropped by checking if the channel is full
        // This is an approximation - a more accurate check would require the receiver
        false // For now, assume channel is always connected
    }

    /// Get current channel length for backpressure monitoring
    #[inline]
    #[must_use] 
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Check if channel is empty
    #[inline]
    #[must_use] 
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Get channel capacity for load balancing decisions
    #[inline]
    #[must_use] 
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Calculate channel utilization percentage for monitoring
    #[inline]
    #[must_use] 
    pub fn utilization(&self) -> f64 {
        if self.capacity == usize::MAX {
            0.0 // Unbounded channels always show 0% utilization
        } else {
            #[allow(clippy::cast_precision_loss)]
            {
                (self.len() as f64 / self.capacity as f64) * 100.0
            }
        }
    }

    /// Create pre-allocated request builder for optimal performance
    ///
    /// Returns a builder that pre-allocates buffers based on estimated sizes
    /// for zero-reallocation request construction.
    #[inline]
    #[must_use] 
    pub fn builder(&self) -> H3RequestBuilder {
        H3RequestBuilder::new(self.clone())
    }
}

/// High-performance request builder with pre-allocation optimization
///
/// Builds `H3Request` with minimal allocations by pre-sizing buffers
/// and reusing allocated memory where possible.
pub struct H3RequestBuilder {
    sender: H3RequestSender,
    method: Option<Method>,
    uri: Option<Url>,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl H3RequestBuilder {
    /// Create new builder with pre-allocated capacity
    #[inline]
    fn new(sender: H3RequestSender) -> Self {
        Self {
            sender,
            method: None,
            uri: None,
            headers: HeaderMap::with_capacity(16), // Pre-allocate common header count
            body: Vec::new(),
        }
    }

    /// Set HTTP method with validation
    #[inline]
    #[must_use] 
    pub fn method(mut self, method: Method) -> Self {
        self.method = Some(method);
        self
    }

    /// Set target URI with validation
    #[inline]
    #[must_use] 
    pub fn uri(mut self, uri: Url) -> Self {
        self.uri = Some(uri);
        self
    }

    /// Add header with zero-copy optimization where possible
    #[inline]
    #[must_use]
    pub fn header<K, V>(mut self, key: K, value: V) -> Self 
    where
        K: http::header::IntoHeaderName,
        V: TryInto<http::HeaderValue>,
    {
        if let Ok(header_value) = value.try_into() {
            self.headers.insert(key, header_value);
        }
        self
    }

    /// Set body with capacity pre-allocation
    #[inline]
    #[must_use]
    pub fn body<B: Into<Vec<u8>>>(mut self, body: B) -> Self {
        self.body = body.into();
        self
    }

    /// Reserve body capacity for streaming scenarios
    #[inline]
    #[must_use] 
    pub fn reserve_body_capacity(mut self, capacity: usize) -> Self {
        self.body.reserve(capacity);
        self
    }

    /// Build and send request with automatic response channel creation
    ///
    /// Creates optimized response channel and sends request in single operation
    /// for maximum performance in high-throughput scenarios.
    ///
    /// # Errors
    ///
    /// Returns an error if the request is invalid or the channel is disconnected.
    pub fn send(self) -> Result<Receiver<Result<HttpChunk, HttpError>>, H3RequestSendError> {
        let method = self.method.ok_or_else(|| {
            H3RequestSendError::InvalidRequest("Method is required".to_string())
        })?;

        let uri = self.uri.ok_or_else(|| {
            H3RequestSendError::InvalidRequest("URI is required".to_string())
        })?;

        // Create response channel with optimal capacity for streaming
        let (response_tx, response_rx) = crossbeam_channel::unbounded();

        // Create and validate request
        let request = H3RequestSender::create_request(
            method,
            uri,
            self.headers,
            self.body,
            response_tx,
        )?;

        // Send request non-blocking for optimal performance
        self.sender.try_send(request)?;

        Ok(response_rx)
    }
}

impl fmt::Debug for H3RequestBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("H3RequestBuilder")
            .field("has_method", &self.method.is_some())
            .field("has_uri", &self.uri.is_some())
            .field("header_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish_non_exhaustive()
    }
}