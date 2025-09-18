//! `Http3Builder` struct and core functionality
//!
//! Contains the main `Http3Builder` struct definition and generic methods
//! for building HTTP requests with zero allocation and elegant fluent interface.

use std::fmt;
use std::sync::Arc;

use ystream::prelude::ChunkHandler;

use url::Url;

use super::types::{
    HttpChunk, HttpClient, HttpError, HttpRequest, HttpChunkHandler,
    ContentType, BodyNotSet
};

/// Main Http3 builder for constructing HTTP requests with fluent API
///
/// Type parameter `S` tracks the body state:
/// - `BodyNotSet`: Default state, body methods available
/// - `BodySet`: Body has been set, only execution methods available
/// - `JsonPathStreaming`: Configured for `JSONPath` array streaming
#[derive(Clone)]
pub struct Http3Builder<S = BodyNotSet> {
    /// HTTP client instance for making requests
    pub(crate) client: HttpClient,
    /// Request being built
    pub(crate) request: HttpRequest,
    /// Type state - stores actual state data, not just a marker
    pub(crate) state: S,
    /// Debug logging enabled flag
    pub(crate) debug_enabled: bool,
    /// Chunk handler for error handling in streaming
    pub(crate) chunk_handler: Option<HttpChunkHandler>,
}

impl<S> Http3Builder<S> {
    /// Enable debug logging for this request
    ///
    /// When enabled, detailed request and response information will be logged
    /// to help with debugging and development.
    ///
    /// # Returns
    /// `Self` for method chaining
    #[must_use]
    pub fn debug(mut self) -> Self {
        self.debug_enabled = true;
        self
    }

    /// Set the target URL for the request
    ///
    /// # Arguments
    /// * `url` - The complete URL to send the request to
    ///
    /// # Returns
    /// `Self` for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let response = Http3Builder::json()
    ///     .url("https://api.example.com/users")
    ///     .get("");
    /// ```
    #[must_use]
    pub fn url(mut self, url: &str) -> Self {
        let parsed_url = match url.parse::<Url>() {
            Ok(parsed) => parsed,
            Err(parse_error) => {
                // Invalid URL provided - log error and keep existing URL
                log::warn!("Invalid URL provided '{url}': {parse_error}. Keeping existing URL.");
                // Return current URL unchanged rather than risk unwrap()
                self.request.url().clone()
            }
        };
        self.request = self.request.with_url(parsed_url);
        self
    }

    /// Set content type using the `ContentType` enum
    ///
    /// # Arguments
    /// * `content_type` - The content type to set for the request
    ///
    /// # Returns
    /// `Self` for method chaining
    #[must_use]
    pub fn content_type(self, content_type: ContentType) -> Self {
        use std::str::FromStr;

        use http::{HeaderName, HeaderValue};

        let content_type_str = content_type.as_str();
        match (
            HeaderName::from_str("content-type"),
            HeaderValue::from_str(content_type_str),
        ) {
            (Ok(name), Ok(value)) => self.header(name, value),
            _ => self, // Skip invalid header
        }
    }

    /// Set request timeout in seconds
    ///
    /// # Arguments  
    /// * `seconds` - Timeout duration in seconds
    ///
    /// # Returns
    /// `Self` for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let response = Http3Builder::json()
    ///     .timeout_seconds(30)
    ///     .get("https://api.example.com/data");
    /// ```
    #[must_use]
    pub fn timeout_seconds(mut self, seconds: u64) -> Self {
        let timeout = std::time::Duration::from_secs(seconds);
        // Store timeout in the request configuration with zero allocation
        self.request = self.request.with_timeout(timeout);
        self
    }

    /// Set retry attempts for failed requests
    ///
    /// # Arguments
    /// * `attempts` - Number of retry attempts (0 disables retries)
    ///
    /// # Returns
    /// `Self` for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let response = Http3Builder::json()
    ///     .retry_attempts(3)
    ///     .get("https://api.example.com/data");
    /// ```
    #[must_use]
    pub fn retry_attempts(mut self, attempts: u32) -> Self {
        // Store retry attempts in the request
        self.request = self.request.with_retry_attempts(attempts);
        self
    }


}

/// Implement `ChunkHandler` trait for `Http3Builder` to support `cyrup_sugars` `on_chunk` pattern
impl<S> ChunkHandler<HttpChunk, HttpError> for Http3Builder<S> {
    fn on_chunk<F>(mut self, handler: F) -> Self
    where
        F: Fn(Result<HttpChunk, HttpError>) -> HttpChunk + Send + Sync + 'static,
    {
        self.chunk_handler = Some(Arc::new(handler));
        self
    }
}

impl<S> fmt::Debug for Http3Builder<S> 
where
    S: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Http3Builder")
            .field("client", &self.client)
            .field("request", &self.request)
            .field("state", &self.state)
            .field("debug_enabled", &self.debug_enabled)
            .field("chunk_handler", &self.chunk_handler.is_some())
            .finish()
    }
}