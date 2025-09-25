//! Fluent AI HTTP3 Public API
//!
//! Zero-allocation HTTP/3 client with fluent builder pattern and streaming-first architecture.
//! All HTTP operations return streams by default, with `.collect()` available for traditional usage.

#![feature(auto_traits)]
#![feature(negative_impls)]
#![feature(allocator_api)]
#![deny(unsafe_code)]
#![warn(clippy::all, clippy::pedantic)]

pub mod auth;
pub mod builder;
pub mod duration_sugar;

// Re-export all public API components
pub use auth::Auth;
pub use builder::*;
pub use duration_sugar::DurationSugar;

// Re-export important types from client package
pub use quyc_client::{HttpChunk, HttpClient, HttpError, HttpRequest};

// Re-export streaming extension trait
pub use quyc_client::builder::execution::HttpStreamExt;

// Re-export authentication types
pub use quyc_client::auth::auth_method::AuthMethod;

// Re-export bytes for public API usage
pub use bytes;
pub use quyc_client::builder::fluent::{DownloadBuilder, DownloadProgress};

// Re-export download configuration and trait for partitioned downloads
pub use quyc_client::operations::{download_config::DownloadConfig, into_download::IntoDownload};

/// Error chunk for `MessageChunk` pattern compatibility
#[derive(Debug, Clone)]
pub struct BadChunk {
    pub error: String,
}

impl BadChunk {
    #[must_use]
    pub fn new(error: String) -> Self {
        Self { error }
    }
}

// Main builder type alias for convenience
pub use builder::core::QuycBuilder;

/// Main Quyc entry point providing static builder methods
pub struct Quyc;

impl Quyc {
    /// Create JSON request with data and set Content-Type to application/json
    #[must_use]
    pub fn json<T: crate::builder::json_data::IntoJsonData>(
        data: T,
    ) -> QuycBuilder<crate::builder::core::BodySet> {
        let client = HttpClient::default();
        QuycBuilder::new(&client).json(data)
    }

    /// Create form request with polymorphic data input and automatic Content-Type detection
    ///
    /// This static method provides exact parity with the builder `form()` method, supporting:
    /// - String form data: `"username=user&password=pass"`
    /// - Array tuples: `&[("username", "user"), ("password", "pass")]`
    /// - Serde serializable structs: Any type implementing `Serialize`
    /// - Multiple arrays: Use `form_arrays()` for fluent syntax
    ///
    /// # Arguments
    /// * `data` - Form data that implements `IntoFormData`
    ///
    /// # Returns
    /// `QuycBuilder<BodySet>` for chaining to terminal methods
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Serialize;
    ///
    /// // String form data
    /// let response1 = Quyc::form("username=user&password=pass")
    ///     .post("https://api.example.com/login");
    ///
    /// // Array tuples
    /// let form_tuples = [("username", "user"), ("password", "pass")];
    /// let response2 = Quyc::form(&form_tuples)
    ///     .post("https://api.example.com/login");
    ///
    /// // Serde struct
    /// #[derive(Serialize)]
    /// struct LoginForm { username: String, password: String }
    /// let form = LoginForm { username: "user".to_string(), password: "pass".to_string() };
    /// let response3 = Quyc::form(&form)
    ///     .post("https://api.example.com/login");
    /// ```
    #[must_use]
    pub fn form<T: crate::builder::form_data::IntoFormData>(
        data: T,
    ) -> QuycBuilder<crate::builder::core::BodySet> {
        let client = HttpClient::default();
        QuycBuilder::new(&client).form(data)
    }

    /// Set Accept header with type support
    #[must_use]
    pub fn accept<A: Into<crate::builder::headers::AcceptValue>>(accept: A) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).accept(accept)
    }

    /// Set content type
    #[must_use]
    pub fn content_type(content_type: crate::builder::core::ContentType) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).content_type(content_type)
    }

    /// Set target URL
    #[must_use]
    pub fn url(url: &str) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).url(url)
    }

    /// Set request timeout with Duration support
    #[must_use]
    pub fn timeout(timeout: std::time::Duration) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).timeout(timeout)
    }

    /// Set retry attempts
    #[must_use]
    pub fn retry(attempts: u32) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).retry(attempts)
    }

    /// Enable debug logging
    #[must_use]
    pub fn debug() -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).debug()
    }

    /// Set single header
    #[must_use]
    pub fn header(key: &str, value: &str) -> QuycBuilder {
        use http::{HeaderName, HeaderValue};
        use std::str::FromStr;
        let client = HttpClient::default();
        match (HeaderName::from_str(key), HeaderValue::from_str(value)) {
            (Ok(name), Ok(val)) => QuycBuilder::new(&client).header(name, val),
            _ => QuycBuilder::new(&client), // Skip invalid headers
        }
    }

    /// Set multiple headers
    #[must_use]
    pub fn headers<H: Into<hashbrown::HashMap<&'static str, &'static str>>>(
        headers: H,
    ) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).headers(headers)
    }

    /// Set Cache-Control header
    #[must_use]
    pub fn cache_control(value: &str) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).cache_control(value)
    }

    /// Set Max-Age directive
    #[must_use]
    pub fn max_age(seconds: u64) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).max_age(seconds)
    }

    /// Set User-Agent header
    #[must_use]
    pub fn user_agent(ua: &str) -> QuycBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).user_agent(ua)
    }

    /// Set request body with type inference
    #[must_use]
    pub fn body<T: crate::builder::body_data::IntoBodyData>(
        body: T,
    ) -> QuycBuilder<crate::builder::core::BodySet> {
        let client = HttpClient::default();
        QuycBuilder::new(&client).body(body)
    }

    /// Configure `JSONPath` streaming
    #[must_use]
    pub fn array_stream(jsonpath: &str) -> QuycBuilder<crate::builder::core::JsonPathStreaming> {
        let client = HttpClient::default();
        QuycBuilder::new(&client).array_stream(jsonpath)
    }

    /// Download file with partitioning support
    #[must_use]
    pub fn download_file<D: quyc_client::operations::into_download::IntoDownload>(
        download: D,
    ) -> quyc_client::builder::fluent::DownloadBuilder {
        let client = HttpClient::default();
        QuycBuilder::new(&client).download_file(download)
    }

    /// Execute a GET request
    ///
    /// # Arguments
    /// * `url` - The URL to send the GET request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, Default)]
    /// struct User { name: String }
    /// impl ystream::prelude::MessageChunk for User {
    ///     fn bad_chunk(error: String) -> Self { Self::default() }
    ///     fn error(&self) -> Option<&str> { None }
    /// }
    ///
    /// let response = Quyc::get::<User>("https://api.example.com/user");
    /// ```
    /// # Panics
    /// Panics if the fallback URL `<http://localhost>` cannot be parsed (should never happen)
    #[must_use]
    pub fn get<T>(url: &str) -> ystream::AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        use http::Method;
        use url::Url;

        let client = HttpClient::default();
        let parsed_url = url.parse::<Url>().unwrap_or_else(|_| {
            Url::parse("http://localhost").unwrap_or_else(|_| {
                // This should never fail - basic URL parsing
                panic!("Critical URL parsing failure: unable to parse basic localhost URL")
            })
        });

        let request = HttpRequest::new(Method::GET, parsed_url, None, None, None);
        let response = client.execute(request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a POST request with intelligent headers
    ///
    /// This method uses the intelligent header detection system to set appropriate
    /// Accept headers based on the expected return type.
    ///
    /// # Arguments
    /// * `url` - The URL to send the POST request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, Default)]
    /// struct Response { id: u32 }
    /// impl ystream::prelude::MessageChunk for Response {
    ///     fn bad_chunk(error: String) -> Self { Self::default() }
    ///     fn error(&self) -> Option<&str> { None }
    /// }
    ///
    /// let response = Quyc::post::<Response>("https://api.example.com/data");
    /// ```
    #[must_use]
    pub fn post<T>(url: &str) -> ystream::AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        let client = HttpClient::default();
        // Create empty body to enable POST method
        QuycBuilder::new(&client).body(()).post(url)
    }

    /// Execute a PUT request with intelligent headers
    ///
    /// This method uses the intelligent header detection system to set appropriate
    /// Accept headers based on the expected return type.
    ///
    /// # Arguments
    /// * `url` - The URL to send the PUT request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, Default)]
    /// struct Response { success: bool }
    /// impl ystream::prelude::MessageChunk for Response {
    ///     fn bad_chunk(error: String) -> Self { Self::default() }
    ///     fn error(&self) -> Option<&str> { None }
    /// }
    ///
    /// let response = Quyc::put::<Response>("https://api.example.com/data");
    /// ```
    #[must_use]
    pub fn put<T>(url: &str) -> ystream::AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        let client = HttpClient::default();
        // Create empty body to enable PUT method
        QuycBuilder::new(&client).body(()).put(url)
    }

    /// Execute a DELETE request
    ///
    /// # Arguments
    /// * `url` - The URL to send the DELETE request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Panics
    /// Panics if the fallback URL `<http://localhost>` cannot be parsed (should never happen)
    #[must_use]
    pub fn delete<T>(url: &str) -> ystream::AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        use http::Method;
        use url::Url;

        let client = HttpClient::default();
        let parsed_url = url.parse::<Url>().unwrap_or_else(|_| {
            Url::parse("http://localhost").unwrap_or_else(|_| {
                // This should never fail - basic URL parsing
                panic!("Critical URL parsing failure: unable to parse basic localhost URL")
            })
        });

        let request = HttpRequest::new(Method::DELETE, parsed_url, None, None, None);
        let response = client.execute(request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a HEAD request
    ///
    /// HEAD requests return only headers and status code, no body content.
    /// This is useful for checking resource metadata, content length, last modified time, etc.
    /// without downloading the actual content.
    ///
    /// # Arguments
    /// * `url` - The URL to send the HEAD request to
    ///
    /// # Returns
    /// `HttpResponse` containing headers and status code (no body)
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let response = Quyc::head("https://api.example.com/large-file.zip");
    /// 
    /// // Check if request was successful
    /// if response.is_success() {
    ///     // Get content length from headers
    ///     if let Some(content_length) = response.header("content-length") {
    ///         println!("File size: {} bytes", content_length.to_str().unwrap_or("unknown"));
    ///     }
    ///     
    ///     // Check last modified time
    ///     if let Some(last_modified) = response.header("last-modified") {
    ///         println!("Last modified: {}", last_modified.to_str().unwrap_or("unknown"));
    ///     }
    /// }
    /// ```
    ///
    /// # Panics
    /// Panics if the fallback URL `<http://localhost>` cannot be parsed (should never happen)
    #[must_use]
    pub fn head(url: &str) -> quyc_client::HttpResponse {
        use http::Method;
        use url::Url;

        let client = HttpClient::default();
        
        // Parse URL with proper error handling (no unwrap/panic)
        let parsed_url = match url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return error response for invalid URLs
                return quyc_client::HttpResponse::error(
                    http::StatusCode::BAD_REQUEST,
                    format!("Invalid URL '{url}': {parse_error}")
                );
            }
        };

        let request = HttpRequest::new(Method::HEAD, parsed_url, None, None, None);
        let response = client.execute(request);
        
        // For HEAD requests, collect headers immediately and return the response
        // No body processing needed since HEAD responses contain no body
        if let Err(e) = response.collect_and_cache_headers() {
            tracing::warn!("Failed to collect headers for HEAD request: {}", e);
        }
        
        response
    }

    /// Execute a PATCH request with intelligent headers
    ///
    /// This method uses the intelligent header detection system to set appropriate
    /// Accept headers based on the expected return type.
    ///
    /// # Arguments
    /// * `url` - The URL to send the PATCH request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, Default)]
    /// struct Response { updated: bool }
    /// impl ystream::prelude::MessageChunk for Response {
    ///     fn bad_chunk(error: String) -> Self { Self::default() }
    ///     fn error(&self) -> Option<&str> { None }
    /// }
    ///
    /// let response = Quyc::patch::<Response>("https://api.example.com/data");
    /// ```
    #[must_use]
    pub fn patch<T>(url: &str) -> ystream::AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        let client = HttpClient::default();
        // Create empty body to enable PATCH method
        QuycBuilder::new(&client).body(()).patch(url)
    }
}

/// Create a new JSON HTTP builder
///
/// Shorthand for `QuycBuilder::new(&HttpClient::default()).content_type(ContentType::ApplicationJson)`
#[must_use]
pub fn json() -> QuycBuilder {
    let client = HttpClient::default();
    QuycBuilder::new(&client).content_type(crate::builder::core::ContentType::ApplicationJson)
}

/// Create a new form-urlencoded HTTP builder
///
/// Shorthand for setting Content-Type to application/x-www-form-urlencoded
#[must_use]
pub fn form() -> QuycBuilder {
    let client = HttpClient::default();
    QuycBuilder::new(&client)
        .content_type(crate::builder::core::ContentType::ApplicationFormUrlEncoded)
}
