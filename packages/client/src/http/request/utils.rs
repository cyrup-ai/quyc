//! Utility methods for HTTP requests
//!
//! This module provides utility functions for HTTP request analysis
//! and content inspection including body presence checks and size calculations.

use super::types::{HttpRequest, RequestBody};

impl HttpRequest {
    /// Check if request has body
    #[inline]
    pub fn has_body(&self) -> bool {
        self.body.is_some()
    }

    /// Get content length if known
    pub fn content_length(&self) -> Option<u64> {
        match &self.body {
            Some(RequestBody::Bytes(bytes)) => Some(bytes.len() as u64),
            Some(RequestBody::Text(text)) => Some(text.len() as u64),
            Some(RequestBody::Json(json)) => serde_json::to_vec(json).ok().map(|v| v.len() as u64),
            Some(RequestBody::Form(form)) => {
                let encoded = serde_urlencoded::to_string(form).ok()?;
                Some(encoded.len() as u64)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use url::Url;

    #[test]
    fn test_has_body() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");

        let empty_request = HttpRequest::get(url.clone());
        assert!(!empty_request.has_body());

        let request_with_body = empty_request.body_text("test");
        assert!(request_with_body.has_body());
    }

    #[test]
    fn test_content_length_bytes() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let request = HttpRequest::post(url).body_bytes("hello world".as_bytes());
        assert_eq!(request.content_length(), Some(11));
    }

    #[test]
    fn test_content_length_text() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let request = HttpRequest::post(url).body_text("hello world");
        assert_eq!(request.content_length(), Some(11));
    }

    #[test]
    fn test_content_length_json() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let data = json!({"key": "value"});
        let request = HttpRequest::post(url).json(&data);
        assert!(request.content_length().is_some());
    }

    #[test]
    fn test_content_length_form() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let mut form = HashMap::new();
        form.insert("key".to_string(), "value".to_string());
        let request = HttpRequest::post(url).form(form);
        assert!(request.content_length().is_some());
    }

    #[test]
    fn test_content_length_none() {
        let url = Url::parse("https://example.com").expect("Failed to parse test URL");
        let request = HttpRequest::get(url);
        assert_eq!(request.content_length(), None);
    }
}
