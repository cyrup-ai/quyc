//! Property accessor methods for HTTP requests
//!
//! This module provides getter methods for accessing HTTP request properties
//! including methods, URLs, headers, body, and configuration options.

use http::{HeaderMap, Method, Version};
use std::time::Duration;
use url::Url;

use super::builder::HttpRequestBuilder;
use super::types::{HttpRequest, RequestBody};

impl HttpRequest {
    /// Create a new request builder
    #[inline]
    #[must_use]
    pub fn builder() -> HttpRequestBuilder {
        HttpRequestBuilder::default()
    }

    /// Get the HTTP method
    #[inline]
    pub fn method(&self) -> &Method {
        &self.method
    }

    /// Get the URL
    #[inline]
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Get the URI as a string (alias for URL compatibility)
    #[inline]
    pub fn uri(&self) -> String {
        self.url.to_string()
    }

    /// Get the headers
    #[inline]
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// Get mutable reference to headers
    #[inline]
    pub fn headers_mut(&mut self) -> &mut HeaderMap {
        &mut self.headers
    }

    /// Get the body
    #[inline]
    pub fn body(&self) -> Option<&RequestBody> {
        self.body.as_ref()
    }

    /// Get the timeout
    #[inline]
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout
    }

    /// Get retry attempts
    #[inline]
    pub fn retry_attempts(&self) -> Option<u32> {
        self.retry_attempts
    }

    /// Get HTTP version
    #[inline]
    pub fn version(&self) -> Version {
        self.version
    }

    /// Check if there were any request building errors
    pub fn has_error(&self) -> bool {
        self.error.is_some()
    }

    /// Get the error message if any
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::Method;
    use url::Url;

    #[test]
    fn test_getters() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let request = HttpRequest::get(url.clone());

        assert_eq!(request.method(), &Method::GET);
        assert_eq!(request.url(), &url);
        assert_eq!(request.uri(), "https://example.com/");
        assert_eq!(request.version(), Version::HTTP_3);
        assert_eq!(request.timeout(), Some(Duration::from_secs(30)));
        assert_eq!(request.retry_attempts(), Some(3));
        assert!(!request.has_error());
        assert_eq!(request.error(), None);
    }

    #[test]
    fn test_error_getters() {
        let request = HttpRequest::get("invalid-url");
        assert!(request.has_error());
        assert_eq!(request.error(), Some("Invalid URL provided"));
    }

    #[test]
    fn test_headers_access() {
        let mut request =
            HttpRequest::get(Url::parse("https://example.com").expect("Failed to parse test URL"));

        // Test immutable access
        assert!(request.headers().is_empty());

        // Test mutable access
        request
            .headers_mut()
            .insert("x-test", "value".parse().unwrap());
        assert_eq!(request.headers().get("x-test").unwrap(), "value");
    }

    #[test]
    fn test_body_getter() {
        let request = HttpRequest::get(Url::parse("https://example.com").unwrap());
        assert!(request.body().is_none());

        let request_with_body = request.body_text("test content");
        assert!(request_with_body.body().is_some());
    }
}
