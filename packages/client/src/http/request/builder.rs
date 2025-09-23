//! HTTP request builder implementation
//!
//! This module provides the `HttpRequestBuilder` for constructing HTTP requests
//! using a fluent builder pattern. It supports method chaining for all major
//! request configuration options.

use http::{HeaderMap, Method};

use super::types::HttpRequest;
use super::url_utils::{SAFE_FALLBACK_URL, create_safe_url};
use crate::protocols::core::HttpMethod;

/// HTTP request builder that implements the `HttpRequestBuilder` trait
#[derive(Debug, Clone)]
pub struct HttpRequestBuilder {
    method: HttpMethod,
    uri: Option<String>,
    headers: HeaderMap,
    #[allow(dead_code)]
    body: Option<bytes::Bytes>,
}

impl HttpRequestBuilder {
    /// Create a new request builder
    #[must_use]
    pub fn new() -> Self {
        Self {
            method: HttpMethod::Get,
            uri: None,
            headers: HeaderMap::new(),
            body: None,
        }
    }

    /// Set the HTTP method
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn method(mut self, method: &Method) -> Self {
        self.method = match *method {
            Method::POST => HttpMethod::Post,
            Method::PUT => HttpMethod::Put,
            Method::DELETE => HttpMethod::Delete,
            Method::PATCH => HttpMethod::Patch,
            Method::HEAD => HttpMethod::Head,
            Method::OPTIONS => HttpMethod::Options,
            Method::TRACE => HttpMethod::Trace,
            Method::CONNECT => HttpMethod::Connect,
            _ => HttpMethod::Get, // Default fallback (includes GET)
        };
        self
    }

    /// Set the URI
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn uri<U: Into<String>>(mut self, uri: U) -> Self {
        self.uri = Some(uri.into());
        self
    }

    /// Set headers
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn headers(mut self, headers: HeaderMap) -> Self {
        self.headers = headers;
        self
    }

    /// Build the final `HttpRequest`
    pub fn build(self) -> HttpRequest {
        let url = match self.uri {
            Some(uri_str) => create_safe_url(&uri_str),
            None => SAFE_FALLBACK_URL.clone(),
        };

        let method = match self.method {
            HttpMethod::Get => Method::GET,
            HttpMethod::Post => Method::POST,
            HttpMethod::Put => Method::PUT,
            HttpMethod::Delete => Method::DELETE,
            HttpMethod::Patch => Method::PATCH,
            HttpMethod::Head => Method::HEAD,
            HttpMethod::Options => Method::OPTIONS,
            HttpMethod::Trace => Method::TRACE,
            HttpMethod::Connect => Method::CONNECT,
        };

        HttpRequest::new(method, url, Some(self.headers), None, None)
    }
}

impl Default for HttpRequestBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::Method;

    #[test]
    fn test_builder_new() {
        let builder = HttpRequestBuilder::new();
        let request = builder.uri("https://example.com").build();
        assert_eq!(request.method(), &Method::GET);
        assert_eq!(request.url().as_str(), "https://example.com/");
    }

    #[test]
    fn test_builder_method() {
        let builder = HttpRequestBuilder::new();
        let request = builder
            .method(&Method::POST)
            .uri("https://example.com")
            .build();
        assert_eq!(request.method(), &Method::POST);
    }

    #[test]
    fn test_builder_fallback_url() {
        let builder = HttpRequestBuilder::new();
        let request = builder.build();
        assert_eq!(request.url().as_str(), SAFE_FALLBACK_URL.as_str());
    }

    #[test]
    fn test_builder_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-test",
            "value".parse().expect("Failed to parse test header value"),
        );

        let builder = HttpRequestBuilder::new();
        let request = builder.uri("https://example.com").headers(headers).build();

        assert_eq!(
            request
                .headers()
                .get("x-test")
                .expect("Test header should be present"),
            "value"
        );
    }
}
