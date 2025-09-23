//! HTTP method implementations with `JSONPath` streaming
//!
//! Terminal methods for executing HTTP requests with `JSONPath` expressions
//! to stream specific parts of the response.

use http::Method;
use serde::de::DeserializeOwned;
use url::Url;
use ystream::AsyncStream;

use crate::builder::core::{JsonPathStreaming, QuycBuilder};

// Terminal methods for JsonPathStreaming state
impl QuycBuilder<JsonPathStreaming> {
    /// Execute a GET request with `JSONPath` streaming
    ///
    /// Returns a stream of deserialized objects matching the `JSONPath` expression.
    ///
    /// # Type Parameters
    /// * `T` - Type to deserialize each matching JSON object into
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::QuycBuilder;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize)]
    /// struct User {
    ///     id: u64,
    ///     name: String,
    /// }
    ///
    /// let users = QuycBuilder::json()
    ///     .array_stream("$.users[*]")
    ///     .get::<User>("https://api.example.com/data");
    /// ```
    pub fn get<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(
                        sender,
                        T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}"))
                    );
                });
            }
        };

        self.request = self.request.with_method(Method::GET).with_url(parsed_url);

        let jsonpath_expr = &self.state.jsonpath_expr;

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: GET {url} (JSONPath: {jsonpath_expr})");
        }

        // Terse delegation to JSONPath infrastructure
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_response(response, jsonpath_expr)
    }

    /// Execute a POST request with `JSONPath` streaming
    ///
    /// # Type Parameters
    /// * `T` - Type to deserialize each matching JSON object into
    pub fn post<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(
                        sender,
                        T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}"))
                    );
                });
            }
        };

        self.request = self.request.with_method(Method::POST).with_url(parsed_url);

        let jsonpath_expr = &self.state.jsonpath_expr;

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: POST {url} (JSONPath: {jsonpath_expr})");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Terse delegation to JSONPath infrastructure
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_response(response, jsonpath_expr)
    }

    /// Execute a PUT request with `JSONPath` streaming
    ///
    /// # Type Parameters
    /// * `T` - Type to deserialize each matching JSON object into
    pub fn put<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(
                        sender,
                        T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}"))
                    );
                });
            }
        };

        self.request = self.request.with_method(Method::PUT).with_url(parsed_url);

        let jsonpath_expr = &self.state.jsonpath_expr;

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: PUT {url} (JSONPath: {jsonpath_expr})");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Terse delegation to JSONPath infrastructure
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_response(response, jsonpath_expr)
    }

    /// Execute a PATCH request with `JSONPath` streaming
    ///
    /// # Type Parameters
    /// * `T` - Type to deserialize each matching JSON object into
    pub fn patch<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(
                        sender,
                        T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}"))
                    );
                });
            }
        };

        self.request = self.request.with_method(Method::PATCH).with_url(parsed_url);

        let jsonpath_expr = &self.state.jsonpath_expr;

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: PATCH {url} (JSONPath: {jsonpath_expr})");
            if let Some(body) = self.request.body() {
                log::debug!("HTTP3 Builder: Request body size: {} bytes", body.len());
            }
        }

        // Terse delegation to JSONPath infrastructure
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_response(response, jsonpath_expr)
    }

    /// Execute a DELETE request with `JSONPath` streaming
    ///
    /// # Type Parameters
    /// * `T` - Type to deserialize each matching JSON object into
    pub fn delete<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(
                        sender,
                        T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}"))
                    );
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::DELETE)
            .with_url(parsed_url);

        let jsonpath_expr = &self.state.jsonpath_expr;

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: DELETE {url} (JSONPath: {jsonpath_expr})");
        }

        // Terse delegation to JSONPath infrastructure
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_response(response, jsonpath_expr)
    }
}
