//! Static factory methods for HTTP request creation
//!
//! This module provides convenient static factory methods for creating HTTP requests
//! with common methods (GET, POST, PUT, DELETE, etc.). Each method handles URL
//! validation gracefully with error state tracking.

use std::time::Duration;
use http::{HeaderMap, Method, Version};
use url::Url;

use super::types::{HttpRequest, RequestBody};
use super::url_utils::create_safe_url;

impl HttpRequest {
    /// Creates a new `HttpRequest`
    #[inline]
    #[must_use] 
    pub fn new(
        method: Method,
        url: Url,
        headers: Option<HeaderMap>,
        body: Option<RequestBody>,
        timeout: Option<Duration>,
    ) -> Self {
        Self {
            method,
            url,
            headers: match headers {
                Some(h) => h,
                None => HeaderMap::new(),
            },
            body,
            timeout: timeout.or_else(|| Some(Duration::from_secs(30))),
            retry_attempts: Some(3),
            version: Version::HTTP_3,
            stream_id: None,
            cors: true,
            follow_redirects: true,
            max_redirects: 10,
            compress: true,
            auth: None,
            cache_control: None,
            etag: None,
            user_agent: Some("fluent-ai-http3/1.0".to_string()),
            referer: None,
            h2_prior_knowledge: false,
            h3_alt_svc: true,
            error: None,
        }
    }

    /// Create GET request
    #[inline]
    pub fn get<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::GET, parsed_url, None, None, None) 
        } else {
            // Create a request with error state - use safe dummy URL
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::GET, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create POST request
    #[inline]
    pub fn post<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::POST, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::POST, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create PUT request
    #[inline]
    pub fn put<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::PUT, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::PUT, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create DELETE request
    #[inline]
    pub fn delete<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::DELETE, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::DELETE, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create PATCH request
    #[inline]
    pub fn patch<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::PATCH, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::PATCH, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create HEAD request
    #[inline]
    pub fn head<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::HEAD, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::HEAD, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }

    /// Create OPTIONS request
    #[inline]
    pub fn options<U: TryInto<Url>>(url: U) -> Self {
        if let Ok(parsed_url) = url.try_into() { 
            Self::new(Method::OPTIONS, parsed_url, None, None, None) 
        } else {
            let dummy_url = create_safe_url("http://invalid.localhost/");
            let mut request = Self::new(Method::OPTIONS, dummy_url, None, None, None);
            request.error = Some("Invalid URL provided".to_string());
            request
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn test_get_request() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::get(url.clone());
        assert_eq!(request.method(), &Method::GET);
        assert_eq!(request.url(), &url);
        assert!(!request.has_error());
    }

    #[test]
    fn test_post_request() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::post(url.clone());
        assert_eq!(request.method(), &Method::POST);
        assert_eq!(request.url(), &url);
        assert!(!request.has_error());
    }

    #[test]
    fn test_invalid_url_handling() {
        // This will fail TryInto<Url> and should create error state
        let request = HttpRequest::get("not-a-url");
        assert!(request.has_error());
        assert_eq!(request.error(), Some("Invalid URL provided"));
    }

    #[test]
    fn test_all_methods() {
        let url = Url::parse("https://example.com").unwrap();
        
        assert_eq!(HttpRequest::get(url.clone()).method(), &Method::GET);
        assert_eq!(HttpRequest::post(url.clone()).method(), &Method::POST);
        assert_eq!(HttpRequest::put(url.clone()).method(), &Method::PUT);
        assert_eq!(HttpRequest::delete(url.clone()).method(), &Method::DELETE);
        assert_eq!(HttpRequest::patch(url.clone()).method(), &Method::PATCH);
        assert_eq!(HttpRequest::head(url.clone()).method(), &Method::HEAD);
        assert_eq!(HttpRequest::options(url.clone()).method(), &Method::OPTIONS);
    }
}