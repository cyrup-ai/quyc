//! HTTP method implementations for requests without bodies
//!
//! Terminal methods for executing HTTP requests (GET, DELETE, `download_file`)
//! when no request body is required.

use http::Method;
use url::Url;
use ystream::AsyncStream;

use crate::builder::core::{BodyNotSet, QuycBuilder};

// Re-export types from client package - using direct types, no confusing aliases
pub use quyc_client::builder::fluent::DownloadBuilder;
pub use quyc_client::http::response::{HttpBodyChunk, HttpChunk};
use quyc_client::operations::HttpOperation;

// Terminal methods for BodyNotSet (no body required)
impl QuycBuilder<BodyNotSet> {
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
    /// use quyc::QuycBuilder;
    ///
    /// let response = QuycBuilder::json()
    ///     .get::<User>("https://api.example.com/users");
    /// ```
    #[must_use]
    pub fn get<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Set intelligent Accept header based on return type T
        let accept_type = crate::builder::intelligent_headers::detect_accept_type::<T>();
        self = self.accept(accept_type);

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

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: GET {url_string}");
        }

        // Execute request and delegate to JSON response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a DELETE request
    ///
    /// # Arguments
    /// * `url` - The URL to send the DELETE request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::QuycBuilder;
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, Default)]
    /// struct DeleteResponse { success: bool }
    /// impl ystream::prelude::MessageChunk for DeleteResponse {
    ///     fn bad_chunk(error: String) -> Self { Self::default() }
    ///     fn error(&self) -> Option<&str> { None }
    /// }
    ///
    /// let response = QuycBuilder::json()
    ///     .delete::<DeleteResponse>("https://api.example.com/users/123");
    /// ```
    #[must_use]
    pub fn delete<T>(mut self, url: &str) -> AsyncStream<T, 1024>
    where
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Set intelligent Accept header based on return type T
        let accept_type = crate::builder::intelligent_headers::detect_accept_type::<T>();
        self = self.accept(accept_type);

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

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: DELETE {url_string}");
        }

        // Execute request and delegate to JSON response processor
        let response = self.client.execute(self.request);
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
    /// use quyc::QuycBuilder;
    ///
    /// let response = QuycBuilder::json()
    ///     .head("https://api.example.com/large-file.zip");
    /// 
    /// // Check if request was successful
    /// if response.is_success() {
    ///     // Get content length from headers
    ///     if let Some(content_length) = response.header("content-length") {
    ///         println!("File size: {} bytes", content_length.to_str().unwrap_or("unknown"));
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn head(mut self, url: &str) -> quyc_client::HttpResponse {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();

        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return error response for invalid URLs
                let error_response = quyc_client::HttpResponse::error(
                    http::StatusCode::BAD_REQUEST,
                    format!("Invalid URL '{url_string}': {parse_error}")
                );
                return error_response;
            }
        };

        self.request = self.request.with_method(Method::HEAD).with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: HEAD {url_string}");
        }

        // Execute request and collect headers immediately
        let response = self.client.execute(self.request);
        
        // For HEAD requests, collect headers immediately and return the response
        // No body processing needed since HEAD responses contain no body
        if let Err(e) = response.collect_and_cache_headers() {
            tracing::warn!("Failed to collect headers for HEAD request: {}", e);
        }
        
        response
    }

    /// Initiate a file download with automatic or manual partitioning
    ///
    /// Accepts either a URL string for simple downloads or a `DownloadConfig`
    /// for advanced partitioned downloads with custom settings.
    ///
    /// # Arguments
    /// * `download` - URL string or `DownloadConfig` for advanced options
    ///
    /// # Returns
    /// `DownloadBuilder` for configuring the download destination
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc, DownloadConfig};
    ///
    /// // Simple download (backward compatible)
    /// let simple = Quyc::new()
    ///     .download_file("https://example.com/file.zip")
    ///     .save("/tmp/file.zip");
    ///
    /// // Advanced partitioned download
    /// let config = DownloadConfig::new("https://example.com/large-file.zip")
    ///     .partition_count(8)
    ///     .no_resume();
    ///
    /// let advanced = Quyc::new()
    ///     .download_file(config)
    ///     .save("/tmp/large-file.zip");
    /// ```
    #[must_use]
    pub fn download_file<D: quyc_client::operations::into_download::IntoDownload>(
        mut self,
        download: D,
    ) -> DownloadBuilder {
        println!("🔧 DEBUG: download_file() method called");

        // Convert input to DownloadConfig via IntoDownload trait
        let config = match download.into_download_config() {
            Ok(config) => config,
            Err(error) => return self.create_error_download_builder(error.to_string()),
        };

        // Parse URL for validation
        let config_url = config.url.clone();
        let parsed_url = match config.url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                return self.create_url_error_download_builder(config_url, parse_error.to_string());
            }
        };

        self.request = self.request.with_method(Method::GET).with_url(parsed_url);

        if self.debug_enabled {
            log::debug!(
                "HTTP3 Builder: DOWNLOAD {} (partitions: {:?})",
                config.url,
                config.partition_count
            );
        }

        let download_op = self.create_download_operation(&config);
        let body_stream = download_op.execute();
        let download_stream = Self::convert_body_stream_to_download_stream(body_stream);

        DownloadBuilder::new(
            download_stream,
            Some(config.clone()),
            self.client.clone(),
            config.url,
        )
    }

    /// Create error download builder for invalid configurations
    fn create_error_download_builder(&self, error_message: String) -> DownloadBuilder {
        let error_stream = ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;
            ystream::emit!(
                sender,
                HttpDownloadChunk::Error {
                    message: format!("Invalid download configuration: {error_message}")
                }
            );
        });
        DownloadBuilder::new(error_stream, None, self.client.clone(), String::new())
    }

    /// Create error download builder for URL parsing errors
    fn create_url_error_download_builder(&self, url: String, error_message: String) -> DownloadBuilder {
        let error_url = url.clone();
        let error_stream = ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;
            ystream::emit!(
                sender,
                HttpDownloadChunk::Error {
                    message: format!("Invalid URL '{error_url}': {error_message}")
                }
            );
        });
        DownloadBuilder::new(error_stream, None, self.client.clone(), url)
    }

    /// Create and configure download operation
    fn create_download_operation(&self, config: &quyc_client::operations::download_config::DownloadConfig) -> quyc_client::operations::download::DownloadOperation {
        use quyc_client::operations::download::DownloadOperation;
        use std::path::PathBuf;

        let mut download_op = DownloadOperation::new(self.client.clone(), config.url.clone())
            .with_config(config.clone());

        // Set up partitions if needed
        if config.partition_count.unwrap_or(1) > 1 {
            println!(
                "🔧 DEBUG: Enabling partitioned download with {} partitions",
                config.partition_count.unwrap_or(1)
            );

            let target_path = config
                .download_directory
                .clone()
                .unwrap_or_else(|| PathBuf::from("./tmp"))
                .join(config.custom_filename.as_deref().unwrap_or("download"));

            download_op = download_op.with_partitions(target_path);
        }

        download_op
    }

    /// Convert `HttpBodyChunk` stream to `HttpDownloadChunk` stream
    fn convert_body_stream_to_download_stream(body_stream: ystream::AsyncStream<quyc_client::http::HttpBodyChunk, 1024>) -> ystream::AsyncStream<quyc_client::http::response::HttpDownloadChunk, 1024> {
        ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;

            let mut total_downloaded = 0u64;

            for body_chunk in body_stream {
                total_downloaded += body_chunk.data.len() as u64;

                ystream::emit!(
                    sender,
                    HttpDownloadChunk::Data {
                        chunk: body_chunk.data.to_vec(),
                        downloaded: total_downloaded,
                        total_size: None,
                    }
                );
            }

            ystream::emit!(sender, HttpDownloadChunk::Complete);
        })
    }
}
