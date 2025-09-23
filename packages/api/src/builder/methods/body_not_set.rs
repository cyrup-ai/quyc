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
        use quyc_client::operations::HttpOperation;
        use quyc_client::operations::download::DownloadOperation;

        use std::path::PathBuf;

        println!("🔧 DEBUG: download_file() method called");

        // Convert input to DownloadConfig via IntoDownload trait
        let config = match download.into_download_config() {
            Ok(config) => config,
            Err(error) => {
                // Return error stream for invalid inputs
                let error_stream = ystream::AsyncStream::with_channel(move |sender| {
                    use quyc_client::http::response::HttpDownloadChunk;
                    ystream::emit!(
                        sender,
                        HttpDownloadChunk::Error {
                            message: format!("Invalid download configuration: {error}")
                        }
                    );
                });
                return DownloadBuilder::new(
                    error_stream,
                    None,
                    self.client.clone(),
                    String::new(),
                );
            }
        };

        // Parse URL for validation
        let config_url = config.url.clone(); // Clone before moving into closure
        let parsed_url = match config.url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                let error_url = config_url.clone();
                let error_stream = ystream::AsyncStream::with_channel(move |sender| {
                    use quyc_client::http::response::HttpDownloadChunk;
                    ystream::emit!(
                        sender,
                        HttpDownloadChunk::Error {
                            message: format!("Invalid URL '{error_url}': {parse_error}")
                        }
                    );
                });
                return DownloadBuilder::new(error_stream, None, self.client.clone(), config_url);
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

        // Use the existing DownloadOperation implementation - no rewriting needed

        // Create DownloadOperation with config
        let mut download_op = DownloadOperation::new(self.client.clone(), config.url.clone())
            .with_config(config.clone());

        // Set up partitions if needed
        if config.partition_count.unwrap_or(1) > 1 {
            println!(
                "🔧 DEBUG: Enabling partitioned download with {} partitions",
                config.partition_count.unwrap_or(1)
            );
            println!(
                "🔧 DEBUG: Config download_directory: {:?}",
                config.download_directory
            );
            println!(
                "🔧 DEBUG: Config custom_filename: {:?}",
                config.custom_filename
            );

            // Generate target path for partitions (use temp directory if no custom path specified)
            let target_path = config
                .download_directory
                .clone()
                .unwrap_or_else(|| PathBuf::from("./tmp"))
                .join(config.custom_filename.as_deref().unwrap_or("download"));

            println!("🔧 DEBUG: Partition target_path: {}", target_path.display());

            download_op = download_op.with_partitions(target_path);
            println!("🔧 DEBUG: Partition manager created successfully");
        } else {
            println!(
                "🔧 DEBUG: Using single download (partition_count: {})",
                config.partition_count.unwrap_or(1)
            );
        }

        // Execute using existing implementation - returns HttpBodyChunk stream
        let body_stream = download_op.execute();

        // Convert HttpBodyChunk stream to HttpDownloadChunk stream using blocking pattern
        let download_stream = ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;

            let mut total_downloaded = 0u64;
            let backoff = crossbeam_utils::Backoff::new();

            // Use blocking pattern to avoid Iterator race condition
            loop {
                if let Some(body_chunk) = body_stream.try_next() {
                    total_downloaded += body_chunk.data.len() as u64;

                    // Convert HttpBodyChunk to HttpDownloadChunk
                    ystream::emit!(
                        sender,
                        HttpDownloadChunk::Data {
                            chunk: body_chunk.data.to_vec(),
                            downloaded: total_downloaded,
                            total_size: None,
                        }
                    );

                    backoff.reset();

                    if body_chunk.is_final {
                        break;
                    }
                    continue;
                }

                // Use backoff pattern for efficient waiting
                if backoff.is_completed() {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    backoff.reset();
                } else {
                    backoff.snooze();
                }
            }

            ystream::emit!(sender, HttpDownloadChunk::Complete);
        });

        DownloadBuilder::new(
            download_stream,
            Some(config.clone()),
            self.client.clone(),
            config.url.clone(),
        )
    }
}
