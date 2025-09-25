//! Builder methods and setters for HTTP requests
//!
//! This module provides fluent API methods for configuring HTTP requests
//! including headers, body content, authentication, and various options.

use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, Method, Version};
use url::Url;
use ystream::prelude::*;

use super::types::{HttpRequest, MultipartField, RequestAuth, RequestBody};
use crate::prelude::*;

impl HttpRequest {
    /// Set the HTTP method
    #[inline]
    #[must_use]
    pub fn with_method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    /// Set the URL
    #[inline]
    #[must_use]
    pub fn with_url(mut self, url: Url) -> Self {
        self.url = url;
        self
    }

    /// Set HTTP version
    #[inline]
    #[must_use]
    pub fn with_version(mut self, version: Version) -> Self {
        self.version = version;
        self
    }

    /// Set the stream ID for HTTP/2 and HTTP/3 multiplexing
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn with_stream_id(mut self, stream_id: u64) -> Self {
        self.stream_id = Some(stream_id);
        self
    }

    /// Add a header
    #[inline]
    #[must_use]
    pub fn header<K, V>(mut self, key: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        if let (Ok(name), Ok(val)) = (key.try_into(), value.try_into()) {
            self.headers.insert(name, val);
        }
        self
    }

    /// Extend headers
    #[inline]
    #[must_use]
    pub fn with_headers(mut self, headers: HeaderMap) -> Self {
        self.headers.extend(headers);
        self
    }
    /// Set body as bytes
    #[inline]
    #[must_use]
    pub fn body_bytes<B: Into<Bytes>>(mut self, body: B) -> Self {
        self.body = Some(RequestBody::Bytes(body.into()));
        self
    }

    /// Set body as text
    #[inline]
    #[must_use]
    pub fn body_text<S: Into<String>>(mut self, body: S) -> Self {
        self.body = Some(RequestBody::Text(body.into()));
        self
    }

    /// Set body as JSON
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn json<T: serde::Serialize>(mut self, json: &T) -> Self {
        match serde_json::to_value(json) {
            Ok(value) => {
                self.body = Some(RequestBody::Json(value));
                self.headers.insert(
                    http::header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                );
                self
            }
            Err(e) => {
                self.error = Some(format!("JSON serialization failed: {e}"));
                self
            }
        }
    }
    /// Set body as form data
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn form(mut self, form: HashMap<String, String>) -> Self {
        self.body = Some(RequestBody::Form(form));
        self.headers.insert(
            http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );
        self
    }

    /// Set body as multipart form
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn multipart(mut self, fields: Vec<MultipartField>) -> Self {
        self.body = Some(RequestBody::Multipart(fields));
        // Content-Type with boundary will be set during serialization
        self
    }

    /// Set streaming body
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn body_stream(mut self, stream: AsyncStream<HttpChunk, 1024>) -> Self {
        self.body = Some(RequestBody::Stream(stream));
        self
    }

    /// Set timeout
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }
    /// Set retry attempts
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn with_retry_attempts(mut self, attempts: u32) -> Self {
        self.retry_attempts = Some(attempts);
        self
    }

    /// Enable/disable CORS
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn cors(mut self, enable: bool) -> Self {
        self.cors = enable;
        self
    }

    /// Enable/disable redirect following
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn follow_redirects(mut self, follow: bool) -> Self {
        self.follow_redirects = follow;
        self
    }

    /// Set maximum redirects
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn max_redirects(mut self, max: u32) -> Self {
        self.max_redirects = max;
        self
    }

    /// Enable/disable compression
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn compress(mut self, enable: bool) -> Self {
        self.compress = enable;
        self
    }
    /// Set basic authentication
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn basic_auth<U, P>(mut self, username: U, password: P) -> Self
    where
        U: Into<String>,
        P: Into<String>,
    {
        self.auth = Some(RequestAuth::Basic {
            username: username.into(),
            password: password.into(),
        });
        self
    }

    /// Set bearer token authentication
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn bearer_auth<T: Into<String>>(mut self, token: T) -> Self {
        self.auth = Some(RequestAuth::Bearer(token.into()));
        self
    }

    /// Set API key authentication
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn api_key<K, V>(mut self, key: K, value: V) -> Self
    where
        K: Into<String>,
        V: Into<String>,
    {
        self.auth = Some(RequestAuth::ApiKey {
            key: key.into(),
            value: value.into(),
        });
        self
    }

    /// Set custom authentication headers
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn custom_auth(mut self, headers: HeaderMap) -> Self {
        self.auth = Some(RequestAuth::Custom(headers));
        self
    }
    /// Set user agent
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn user_agent<S: Into<String>>(mut self, user_agent: S) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Set referer
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn referer<S: Into<String>>(mut self, referer: S) -> Self {
        self.referer = Some(referer.into());
        self
    }

    /// Add query parameters
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn query<K, V>(mut self, params: &[(K, V)]) -> Self
    where
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut query_pairs = self.url.query_pairs_mut();
        for (key, value) in params {
            query_pairs.append_pair(key.as_ref(), value.as_ref());
        }
        drop(query_pairs);
        self
    }

    /// Add query parameters with builder pattern - alias for query method
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn with_query_params<K, V>(self, params: &[(K, V)]) -> Self
    where
        K: AsRef<str>,
        V: AsRef<str>,
    {
        self.query(params)
    }
    /// Enable HTTP/2 prior knowledge
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn h2_prior_knowledge(mut self, enable: bool) -> Self {
        self.h2_prior_knowledge = enable;
        self
    }

    /// Enable HTTP/3 Alt-Svc
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn h3_alt_svc(mut self, enable: bool) -> Self {
        self.h3_alt_svc = enable;
        self
    }

    /// Set error state for deferred error handling
    #[inline]
    #[must_use = "Request builder methods return a new request and should be used"]
    pub fn with_error(mut self, error: String) -> Self {
        self.error = Some(error);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::Method;
    use serde_json::json;
    use url::Url;

    #[test]
    fn test_with_method() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::get(url).with_method(Method::POST);
        assert_eq!(request.method(), &Method::POST);
    }

    #[test]
    fn test_header_setting() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::get(url)
            .header("x-test", "value")
            .header("authorization", "bearer token");

        assert_eq!(request.headers().get("x-test").unwrap(), "value");
        assert_eq!(
            request.headers().get("authorization").unwrap(),
            "bearer token"
        );
    }
    #[test]
    fn test_json_body() {
        let url = Url::parse("https://example.com").unwrap();
        let data = json!({"key": "value"});
        let request = HttpRequest::post(url).json(&data);

        assert!(matches!(request.body(), Some(RequestBody::Json(_))));
        assert_eq!(
            request.headers().get("content-type").unwrap(),
            "application/json"
        );
    }

    #[test]
    fn test_form_body() {
        let url = Url::parse("https://example.com").unwrap();
        let mut form = HashMap::new();
        form.insert("key".to_string(), "value".to_string());

        let request = HttpRequest::post(url).form(form);

        assert!(matches!(request.body(), Some(RequestBody::Form(_))));
        assert_eq!(
            request.headers().get("content-type").unwrap(),
            "application/x-www-form-urlencoded"
        );
    }

    #[test]
    fn test_auth_methods() {
        let url = Url::parse("https://example.com").unwrap();

        let basic_request = HttpRequest::get(url.clone()).basic_auth("user", "pass");
        assert!(matches!(
            basic_request.auth,
            Some(RequestAuth::Basic { .. })
        ));

        let bearer_request = HttpRequest::get(url.clone()).bearer_auth("token");
        assert!(matches!(bearer_request.auth, Some(RequestAuth::Bearer(_))));

        let api_key_request = HttpRequest::get(url).api_key("x-api-key", "secret");
        assert!(matches!(
            api_key_request.auth,
            Some(RequestAuth::ApiKey { .. })
        ));
    }

    #[test]
    fn test_query_parameters() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::get(url).query(&[("param1", "value1"), ("param2", "value2")]);

        assert!(request.url().query().unwrap().contains("param1=value1"));
        assert!(request.url().query().unwrap().contains("param2=value2"));
    }

    #[test]
    fn test_configuration_options() {
        let url = Url::parse("https://example.com").unwrap();
        let request = HttpRequest::get(url)
            .with_timeout(Duration::from_secs(60))
            .with_retry_attempts(5)
            .cors(false)
            .follow_redirects(false)
            .max_redirects(5)
            .compress(false)
            .h2_prior_knowledge(true)
            .h3_alt_svc(false);

        assert_eq!(request.timeout(), Some(Duration::from_secs(60)));
        assert_eq!(request.retry_attempts(), Some(5));
        assert!(!request.cors);
        assert!(!request.follow_redirects);
        assert_eq!(request.max_redirects, 5);
        assert!(!request.compress);
        assert!(request.h2_prior_knowledge);
        assert!(!request.h3_alt_svc);
    }
}
