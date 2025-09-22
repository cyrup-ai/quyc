//! Fluent API extensions and utilities
//!
//! Provides additional fluent interface components including download
//! functionality and progress tracking for enhanced user experience.

// Pure streams - no futures imports needed

use crate::utils::PathResolver;
use ystream::prelude::MessageChunk;

/// Main fluent builder for HTTP requests
///
/// Provides a fluent interface for building and executing HTTP requests
/// with method chaining and configuration options.
pub struct FluentBuilder {
    // Implementation will be added as needed
}

impl FluentBuilder {
    /// Create a new fluent builder
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }
}

impl Default for FluentBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for download-specific operations
///
/// Provides a fluent interface for configuring and executing file downloads
/// with progress tracking and error handling.
pub struct DownloadBuilder {
    stream: crate::http::response::HttpDownloadStream,
    partition_config: Option<crate::operations::download_config::DownloadConfig>,
    client: crate::client::HttpClient,
    url: String,
}

impl DownloadBuilder {
    /// Create a new download builder with the provided stream
    ///
    /// # Arguments
    /// * `stream` - Download stream from HTTP client
    /// * `config` - Optional partition configuration for advanced downloads
    /// * `client` - HTTP client for download operations
    #[must_use]
    pub fn new(
        stream: crate::http::response::HttpDownloadStream,
        config: Option<crate::operations::download_config::DownloadConfig>,
        client: crate::client::HttpClient,
        url: String,
    ) -> Self {
        Self {
            stream,
            partition_config: config,
            client,
            url,
        }
    }

    /// Set the number of partitions for parallel downloading
    ///
    /// Configures the download to use multiple concurrent partitions for faster
    /// downloads of large files. Creates or updates the partition configuration.
    ///
    /// # Arguments
    /// * `count` - Number of partitions to use (must be >= 1)
    ///
    /// # Returns
    /// `Self` - Builder instance for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let progress = Quyc::new()
    ///     .download_file("https://example.com/large-file.zip")
    ///     .partitions(4)
    ///     .save("/tmp/downloaded-file.zip");
    /// ```
    #[must_use]
    pub fn partitions(mut self, count: usize) -> Self {
        // Ensure partition count is at least 1
        let partition_count = count.max(1);
        
        // Update or create partition configuration
        match &mut self.partition_config {
            Some(config) => {
                // Update existing configuration
                config.partition_count = Some(partition_count);
            }
            None => {
                // Create new configuration with URL and partition count
                let mut config = crate::operations::download_config::DownloadConfig::new(&self.url);
                config.partition_count = Some(partition_count);
                self.partition_config = Some(config);
            }
        }
        
        self
    }

    /// Check if this download should use partitioning
    ///
    /// Returns true if partition configuration is present and specifies
    /// more than 1 partition for parallel downloading.
    #[must_use]
    pub fn should_partition(&self) -> bool {
        self.partition_config
            .as_ref()
            .is_some_and(|config| config.partition_count.unwrap_or(1) > 1)
    }

    /// Save the downloaded file to a local path
    ///
    /// Downloads the file from the stream and saves it to the specified
    /// local filesystem path with progress tracking.
    ///
    /// # Arguments
    /// * `local_path` - Local filesystem path where the file should be saved
    ///
    /// # Returns
    /// `DownloadProgress` - Download progress information
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let progress = Quyc::new()
    ///     .download_file("https://example.com/large-file.zip")
    ///     .save("/tmp/downloaded-file.zip");
    ///
    /// println!("Downloaded {} bytes to {}",
    ///     progress.bytes_written,
    ///     progress.local_path);
    ///
    /// if let Some(percentage) = progress.progress_percentage() {
    ///     println!("Download completed: {:.1}%", percentage);
    /// }
    /// ```
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn save(self, local_path: &str) -> ystream::AsyncStream<DownloadProgress, 1024> {
        let local_path = local_path.to_string();
        
        // Check if partition configuration has been set
        let stream = if let Some(partition_config) = self.partition_config {
            println!("🔧 DEBUG: DownloadBuilder.save() - Using partition config with {} partitions", 
                     partition_config.partition_count.unwrap_or(1));
            
            // Create a new partitioned download with the updated configuration
            use crate::operations::download::DownloadOperation;
            use crate::operations::HttpOperation;
            
            let mut download_op = DownloadOperation::new(self.client.clone(), self.url.clone())
                .with_config(partition_config.clone());
            
            // Set up partitions if needed
            if partition_config.partition_count.unwrap_or(1) > 1 {
                use std::path::PathBuf;
                let target_path = PathBuf::from(&local_path);
                download_op = download_op.with_partitions(target_path);
            }
            
            // Execute the download operation to get the HttpBodyChunk stream
            let body_stream = download_op.execute();
            
            // Convert HttpBodyChunk stream to HttpDownloadChunk stream
            ystream::AsyncStream::with_channel(move |sender| {
                use crate::http::response::HttpDownloadChunk;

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

                        if body_chunk.is_final {
                            ystream::emit!(sender, HttpDownloadChunk::Complete);
                            break;
                        }
                    } else {
                        // Use backoff pattern for efficient waiting
                        if backoff.is_completed() {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                            backoff.reset();
                        } else {
                            backoff.snooze();
                        }
                    }
                }
            })
        } else {
            println!("🔧 DEBUG: DownloadBuilder.save() - Using original stream (no partition config)");
            self.stream
        };

        ystream::AsyncStream::with_channel(move |sender| {
            let mut total_written = 0;
            let mut chunk_count = 0;
            let mut total_size = None;

            // Use blocking file I/O - pure streams, no async
            let mut file = match std::fs::File::create(&local_path) {
                Ok(f) => f,
                Err(e) => {
                    let error_msg = format!("Failed to create file {local_path}: {e}");
                    ystream::emit!(sender, DownloadProgress::bad_chunk(error_msg));
                    return;
                }
            };

            // Use blocking pattern to avoid Iterator race condition
            let backoff = crossbeam_utils::Backoff::new();
            
            loop {
                if let Some(download_chunk) = stream.try_next() {
                    backoff.reset();
                    
                    match download_chunk {
                        crate::http::response::HttpDownloadChunk::Data {
                            chunk,
                            downloaded,
                            total_size: chunk_total_size,
                        } => {
                            use std::io::Write;
                            let _bytes_written = match file.write(&chunk) {
                                Ok(n) => n,
                                Err(e) => {
                                    let error_msg =
                                        format!("Failed to write to file {local_path}: {e}");
                                    ystream::emit!(sender, DownloadProgress::bad_chunk(error_msg));
                                    return;
                                }
                            };
                            total_written = downloaded;
                            if let Some(size) = chunk_total_size {
                                total_size = Some(size);
                            }
                            chunk_count += 1;

                            // Emit progress update for each chunk
                            ystream::emit!(
                                sender,
                                DownloadProgress {
                                    chunk_count,
                                    bytes_written: total_written,
                                    total_size,
                                    local_path: local_path.clone(),
                                    is_complete: false,
                                    error_message: None,
                                }
                            );
                        }
                        crate::http::response::HttpDownloadChunk::Complete => {
                            // Download completed successfully
                            break;
                        }
                        crate::http::response::HttpDownloadChunk::Error { message } => {
                            let error_msg = format!("Download error: {message}");
                            ystream::emit!(sender, DownloadProgress::bad_chunk(error_msg));
                            return;
                        }
                        crate::http::response::HttpDownloadChunk::Progress {
                            downloaded,
                            total_size: chunk_total_size,
                        } => {
                            // Progress-only updates, no data to write
                            total_written = downloaded;
                            if let Some(size) = chunk_total_size {
                                total_size = Some(size);
                            }

                            // Emit progress update for progress-only chunks
                            ystream::emit!(
                                sender,
                                DownloadProgress {
                                    chunk_count,
                                    bytes_written: total_written,
                                    total_size,
                                    local_path: local_path.clone(),
                                    is_complete: false,
                                    error_message: None,
                                }
                            );
                        }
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

            ystream::emit!(
                sender,
                DownloadProgress {
                    chunk_count,
                    bytes_written: total_written,
                    total_size,
                    local_path: local_path.clone(),
                    is_complete: true,
                    error_message: None,
                }
            );
        })
    }

    /// Set a custom destination path (alternative to save)
    ///
    /// Provides a fluent alternative to the save method for setting
    /// the download destination.
    ///
    /// # Arguments
    /// * `path` - Local filesystem path for the download
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let progress = Quyc::new()
    ///     .download_file("https://example.com/file.zip")
    ///     .destination("/downloads/file.zip");
    /// ```
    #[must_use]
    pub fn destination(self, path: &str) -> ystream::AsyncStream<DownloadProgress, 1024> {
        self.save(path)
    }

    /// Start the download with progress monitoring
    ///
    /// Alias for `save()` that emphasizes the streaming nature of the download.
    ///
    /// # Arguments
    /// * `local_path` - Local filesystem path for the download
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let progress = Quyc::new()
    ///     .download_file("https://example.com/file.zip")
    ///     .start("/downloads/file.zip");
    /// ```
    #[must_use]
    pub fn start(self, local_path: &str) -> ystream::AsyncStream<DownloadProgress, 1024> {
        self.save(local_path)
    }

    /// Resolve target path using intelligent path resolution
    ///
    /// # Errors
    /// Returns path resolution error if URL parsing fails or filename is unsafe
    fn resolve_target_path(
        config: &crate::operations::download_config::DownloadConfig,
    ) -> Result<std::path::PathBuf, crate::utils::PathResolutionError> {
        let resolver = PathResolver::new().with_base_directory(
            config
                .download_directory
                .clone()
                .unwrap_or_else(std::env::temp_dir),
        );

        // Use custom filename if provided, otherwise extract from URL
        let filename = if let Some(custom_name) = &config.custom_filename {
            // For custom filename, we need to sanitize it
            // Since sanitize_filename is private, we'll create a simple validation here
            if custom_name.contains("..") || custom_name.contains('/') || custom_name.contains('\\')
            {
                return Err(crate::utils::PathResolutionError::UnsafeFilename(
                    custom_name.clone(),
                ));
            }
            let sanitized: String = custom_name
                .chars()
                .filter(|&c| c != '\0' && c != '\x1f' && c.is_ascii_graphic())
                .collect();
            if sanitized.is_empty() {
                return Err(crate::utils::PathResolutionError::EmptyFilename);
            }
            sanitized
        } else {
            resolver.resolve_filename_from_url(&config.url)?
        };

        Ok(resolver.resolve_download_path(&filename))
    }

    /// Build and return the appropriate download stream
    ///
    /// Returns either a `PartitionedDownloadStream` for multi-partition downloads
    /// or the existing single download stream based on configuration.
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    ///
    /// let stream = Quyc::new()
    ///     .download_file("https://example.com/large-file.zip")
    ///     .build();
    /// ```
    #[must_use]
    pub fn build(self) -> ystream::AsyncStream<crate::http::response::HttpBodyChunk, 1024> {
        // Check if partitioning should be used
        if self.should_partition() {
            // Use partitioned download stream
            self.build_partitioned_stream()
        } else {
            // Use existing single download stream
            self.build_single_stream()
        }
    }

    /// Build partitioned download stream for multi-partition downloads
    fn build_partitioned_stream(
        self,
    ) -> ystream::AsyncStream<crate::http::response::HttpBodyChunk, 1024> {
        use crate::operations::partitioned_stream::PartitionedDownloadStream;

        // Extract configuration
        if let Some(ref config) = self.partition_config {
            // Resolve target path using intelligent path resolution
            let target_path = match Self::resolve_target_path(config) {
                Ok(path) => path,
                Err(e) => {
                    // Return error stream if path resolution fails
                    return ystream::AsyncStream::with_channel(move |sender| {
                        ystream::emit!(
                            sender,
                            crate::http::response::HttpBodyChunk::bad_chunk(format!(
                                "Path resolution failed: {e}"
                            ))
                        );
                    });
                }
            };

            // Create partition manager with resolved path
            let partition_manager = crate::operations::partition_manager::PartitionManager::new(
                config.clone(),
                &target_path,
            );

            // Use actual stored client instead of dummy
            let client = self.client;

            // Extract URL from config
            let url = config.url.clone();

            // Create and execute partitioned stream
            let partitioned_stream =
                PartitionedDownloadStream::new(client, url, config.clone(), partition_manager);

            partitioned_stream.execute()
        } else {
            // Fallback to single stream if no config
            self.build_single_stream()
        }
    }

    /// Build single download stream for traditional downloads
    fn build_single_stream(
        self,
    ) -> ystream::AsyncStream<crate::http::response::HttpBodyChunk, 1024> {
        // Convert HttpDownloadStream to HttpBodyChunk stream
        ystream::AsyncStream::with_channel(move |sender| {
            for download_chunk in self.stream {
                match download_chunk {
                    crate::http::response::HttpDownloadChunk::Data {
                        chunk, downloaded, ..
                    } => {
                        let chunk_len = chunk.len() as u64;
                        let body_chunk = crate::http::response::HttpBodyChunk {
                            data: bytes::Bytes::from(chunk),
                            offset: downloaded.saturating_sub(chunk_len),
                            is_final: false,
                            timestamp: std::time::Instant::now(),
                        };
                        ystream::emit!(sender, body_chunk);
                    }
                    crate::http::response::HttpDownloadChunk::Complete => {
                        // Emit final chunk
                        let final_chunk = crate::http::response::HttpBodyChunk {
                            data: bytes::Bytes::new(),
                            offset: 0,
                            is_final: true,
                            timestamp: std::time::Instant::now(),
                        };
                        ystream::emit!(sender, final_chunk);
                        break;
                    }
                    crate::http::response::HttpDownloadChunk::Error { message } => {
                        let error_chunk = crate::http::response::HttpBodyChunk::bad_chunk(message);
                        ystream::emit!(sender, error_chunk);
                        break;
                    }
                    crate::http::response::HttpDownloadChunk::Progress { .. } => {
                        // Skip progress-only updates in body stream
                    }
                }
            }
        })
    }
}

/// Download progress information for saved files
///
/// Contains detailed information about a completed or in-progress download
/// including byte counts, progress percentage, and completion status.
#[derive(Debug, Clone, Default)]
pub struct DownloadProgress {
    /// Number of chunks received during download
    pub chunk_count: u32,
    /// Total bytes written to local file
    pub bytes_written: u64,
    /// Total expected file size if known from headers
    pub total_size: Option<u64>,
    /// Local filesystem path where file was saved
    pub local_path: String,
    /// Whether the download completed successfully
    pub is_complete: bool,
    /// Error message if the download failed
    pub error_message: Option<String>,
}

impl ystream::prelude::MessageChunk for DownloadProgress {
    fn bad_chunk(error: String) -> Self {
        DownloadProgress {
            chunk_count: 0,
            bytes_written: 0,
            total_size: None,
            local_path: "[ERROR]".to_string(),
            is_complete: false,
            error_message: Some(error),
        }
    }

    fn error(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    fn is_error(&self) -> bool {
        self.error_message.is_some()
    }
}

impl DownloadProgress {
    /// Calculate progress percentage if total size is known
    ///
    /// Returns the download progress as a percentage (0.0 to 100.0)
    /// if the total file size was provided in HTTP headers.
    ///
    /// # Returns
    /// `Option<f64>` - Progress percentage, or None if total size unknown
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::builder::fluent::DownloadProgress;
    ///
    /// let progress = DownloadProgress {
    ///     chunk_count: 42,
    ///     bytes_written: 1024000,
    ///     total_size: Some(2048000),
    ///     local_path: "/tmp/file.zip".to_string(),
    ///     is_complete: false,
    /// };
    ///
    /// if let Some(percentage) = progress.progress_percentage() {
    ///     println!("Download progress: {:.1}%", percentage);
    /// }
    /// ```
    #[must_use]
    pub fn progress_percentage(&self) -> Option<f64> {
        self.total_size.map(|total| {
            if total == 0 {
                100.0
            } else {
                // Use saturation arithmetic to avoid overflow and maintain precision
                // For maximum precision, convert to f64 early and avoid integer truncation
                // Precision loss acceptable for progress percentage calculations
                #[allow(clippy::cast_precision_loss)]
                let bytes_written = self.bytes_written as f64;
                #[allow(clippy::cast_precision_loss)]
                let total_size = total as f64;

                (bytes_written / total_size) * 100.0
            }
        })
    }

    /// Check if download is complete
    ///
    /// Returns true if the download has finished successfully.
    ///
    /// # Examples
    /// ```no_run
    /// # use quyc::builder::fluent::DownloadProgress;
    /// # let progress = DownloadProgress {
    /// #     chunk_count: 42,
    /// #     bytes_written: 2048000,
    /// #     total_size: Some(2048000),
    /// #     local_path: "/tmp/file.zip".to_string(),
    /// #     is_complete: true,
    /// # };
    /// if progress.is_finished() {
    ///     println!("Download completed: {}", progress.local_path);
    /// }
    /// ```
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.is_complete
    }

    /// Get a human-readable status string
    ///
    /// Returns a formatted string describing the current download status.
    ///
    /// # Examples
    /// ```no_run
    /// # use quyc::builder::fluent::DownloadProgress;
    /// # let progress = DownloadProgress {
    /// #     chunk_count: 42,
    /// #     bytes_written: 1024000,
    /// #     total_size: Some(2048000),
    /// #     local_path: "/tmp/file.zip".to_string(),
    /// #     is_complete: false,
    /// # };
    /// println!("Status: {}", progress.status_string());
    /// ```
    #[must_use]
    pub fn status_string(&self) -> String {
        if self.is_complete {
            format!(
                "Completed: {} bytes saved to {}",
                self.bytes_written, self.local_path
            )
        } else if let Some(percentage) = self.progress_percentage() {
            format!(
                "In progress: {:.1}% ({} / {} bytes)",
                percentage,
                self.bytes_written,
                self.total_size.unwrap_or(0)
            )
        } else {
            format!("In progress: {} bytes downloaded", self.bytes_written)
        }
    }
}
