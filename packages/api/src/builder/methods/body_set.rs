//! HTTP method implementations for requests with bodies
//!
//! Terminal methods for executing HTTP requests (POST, PUT, PATCH)
//! when a request body has been set.

use ystream::AsyncStream;
use http::Method;
use url::Url;

use crate::builder::core::{BodySet, Http3Builder};

// Re-export types from client package - using direct types, no confusing aliases
pub use quyc_client::http::response::HttpChunk;

// Terminal methods for BodySet (body has been set)
impl Http3Builder<BodySet> {
    /// Execute a POST request
    ///
    /// # Arguments
    /// * `url` - The URL to send the POST request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize)]
    /// struct CreateUser {
    ///     name: String,
    ///     email: String,
    /// }
    ///
    /// #[derive(Deserialize)]
    /// struct UserResponse {
    ///     id: u32,
    ///     name: String,
    /// }
    ///
    /// let user = CreateUser {
    ///     name: "John Doe".to_string(),
    ///     email: "john@example.com".to_string(),
    /// };
    ///
    /// let response = Http3Builder::json()
    ///     .body(&user)
    ///     .post::<UserResponse>("https://api.example.com/users");
    /// ```
    pub fn post<T>(mut self, url: &str) -> AsyncStream<T, 1024> 
    where 
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();
        
        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(sender, T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::POST)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: POST {url}");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Execute request and delegate to JSON response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a PUT request
    ///
    /// # Arguments
    /// * `url` - The URL to send the PUT request to
    ///
    /// # Returns
    /// `AsyncStream<HttpChunk, 1024>` for streaming the response
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct UpdateUser {
    ///     name: String,
    ///     email: String,
    /// }
    ///
    /// let user = UpdateUser {
    ///     name: "Jane Doe".to_string(),
    ///     email: "jane@example.com".to_string(),
    /// };
    ///
    /// let response = Http3Builder::json()
    ///     .body(&user)
    ///     .put("https://api.example.com/users/123");
    /// ```
    pub fn put<T>(mut self, url: &str) -> AsyncStream<T, 1024> 
    where 
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();
        
        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(sender, T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::PUT)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: PUT {url}");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Execute request and delegate to JSON response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a PATCH request
    ///
    /// # Arguments
    /// * `url` - The URL to send the PATCH request to
    ///
    /// # Returns
    /// `AsyncStream<HttpChunk, 1024>` for streaming the response
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct PatchUser {
    ///     email: String,
    /// }
    ///
    /// let update = PatchUser {
    ///     email: "newemail@example.com".to_string(),
    /// };
    ///
    /// let response = Http3Builder::json()
    ///     .body(&update)
    ///     .patch("https://api.example.com/users/123");
    /// ```
    pub fn patch(mut self, url: &str) -> AsyncStream<HttpChunk, 1024> {
        // Parse URL for validation
        let parsed_url = match url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                let url_string = url.to_string();
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(sender, HttpChunk::Error(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::PATCH)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: PATCH {url}");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Execute request and delegate to raw response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_raw_response(response)
    }
}