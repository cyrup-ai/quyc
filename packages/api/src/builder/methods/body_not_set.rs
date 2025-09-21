//! HTTP method implementations for requests without bodies
//!
//! Terminal methods for executing HTTP requests (GET, DELETE, `download_file`)
//! when no request body is required.

use ystream::AsyncStream;
use http::Method;
use url::Url;

use crate::builder::core::{BodyNotSet, QuycBuilder};

// Re-export types from client package - using direct types, no confusing aliases
pub use quyc_client::http::response::{HttpChunk, HttpBodyChunk};
pub use quyc_client::builder::fluent::DownloadBuilder;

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
                    ystream::emit!(sender, T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::GET)
            .with_url(parsed_url);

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
    where T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static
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
                    ystream::emit!(sender, T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}")));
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
    pub fn download_file<D: quyc_client::operations::into_download::IntoDownload>(mut self, download: D) -> DownloadBuilder {
        use quyc_client::operations::download_config::DownloadConfig;
        
        // Convert input to DownloadConfig via IntoDownload trait
        let config = match download.into_download_config() {
            Ok(config) => config,
            Err(error) => {
                // Return error stream for invalid inputs
                let error_stream = ystream::AsyncStream::with_channel(move |sender| {
                    use quyc_client::http::response::HttpDownloadChunk;
                    ystream::emit!(sender, HttpDownloadChunk::Error { 
                        message: format!("Invalid download configuration: {error}") 
                    });
                });
                return DownloadBuilder::new(error_stream, None, self.client.clone());
            }
        };

        // Parse URL for validation
        let parsed_url = match config.url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                let error_stream = ystream::AsyncStream::with_channel(move |sender| {
                    use quyc_client::http::response::HttpDownloadChunk;
                    ystream::emit!(sender, HttpDownloadChunk::Error { 
                        message: format!("Invalid URL '{}': {}", config.url, parse_error) 
                    });
                });
                return DownloadBuilder::new(error_stream, None, self.client.clone());
            }
        };

        self.request = self
            .request
            .with_method(Method::GET)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: DOWNLOAD {} (partitions: {:?})", 
                       config.url, config.partition_count);
        }

        // Execute request using standard HttpClient pattern
        let response = self.client.execute(self.request);
        
        // Extract content-length for smart partitioning
        let content_length = response.headers()
            .iter()
            .find(|header| header.name == http::header::CONTENT_LENGTH)
            .and_then(|header| header.value.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        
        // Resolve partition count considering content-length
        let final_config = DownloadConfig {
            partition_count: Some(config.resolve_partition_count(content_length)),
            ..config
        };
        
        // Convert HttpResponse body stream to download stream
        let download_stream = ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;
            
            let body_stream = response.into_body_stream();
            let mut total_downloaded = 0u64;
            
            for chunk in body_stream {
                // Update cumulative download counter
                total_downloaded += chunk.data.len() as u64;
                
                let download_chunk = if chunk.is_final {
                    // Final chunk - emit data first if present, then complete
                    if !chunk.data.is_empty() {
                        ystream::emit!(sender, HttpDownloadChunk::Data {
                            chunk: chunk.data.to_vec(),
                            downloaded: total_downloaded,
                            total_size: content_length,
                        });
                    }
                    HttpDownloadChunk::Complete 
                } else if !chunk.data.is_empty() {
                    // Regular data chunk
                    HttpDownloadChunk::Data {
                        chunk: chunk.data.to_vec(),
                        downloaded: total_downloaded,
                        total_size: content_length,
                    }
                } else {
                    // Empty non-final chunk - emit progress only
                    HttpDownloadChunk::Progress {
                        downloaded: total_downloaded,
                        total_size: content_length,
                    }
                };
                
                ystream::emit!(sender, download_chunk);
                
                if chunk.is_final {
                    break;
                }
            }
        });
        
        DownloadBuilder::new(download_stream, Some(final_config), self.client.clone())
    }
}