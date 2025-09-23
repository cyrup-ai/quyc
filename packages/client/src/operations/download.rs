//! Download Operations Module - File downloads with progress, resume, and throttling

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, Method};
use std::path::Path;
use std::time::Instant;
use url::Url;
use ystream::AsyncStream;

use crate::{
    client::HttpClient,
    http::request::HttpRequest,
    http::response::HttpBodyChunk,
    operations::HttpOperation,
    operations::{
        download_config::DownloadConfig, partition_manager::PartitionManager, partitioned_download,
    },
};

/// Type alias for download stream
pub type DownloadStream = AsyncStream<HttpBodyChunk, 1024>;

/// Download operation with progress tracking and resume capability
pub struct DownloadOperation {
    client: HttpClient,
    url: String,
    headers: HeaderMap,
    resume_from: Option<u64>,

    // New fields for partitioned downloads
    partition_manager: Option<PartitionManager>,
    config: DownloadConfig,
}

impl DownloadOperation {
    /// Create a new download operation
    #[inline]
    #[must_use]
    pub fn new(client: HttpClient, url: String) -> Self {
        Self {
            client,
            url: url.clone(),
            headers: HeaderMap::new(),
            resume_from: None,
            partition_manager: None,
            config: DownloadConfig::new(url),
        }
    }

    /// Add custom header
    #[inline]
    #[must_use]
    pub fn header(mut self, key: &str, value: &str) -> Self {
        if let (Ok(header_name), Ok(header_value)) = (
            HeaderName::from_bytes(key.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            self.headers.insert(header_name, header_value);
        }
        // Invalid headers are silently ignored - errors will surface during request execution as stream events
        self
    }

    /// Set headers from a `HeaderMap`
    #[inline]
    #[must_use]
    pub fn headers(mut self, headers: HeaderMap) -> Self {
        self.headers = headers;
        self
    }

    /// Set the byte offset to resume the download from
    #[inline]
    #[must_use]
    pub fn resume_from(mut self, offset: u64) -> Self {
        self.resume_from = Some(offset);
        self
    }

    /// Set download configuration for partitioned downloads
    #[must_use]
    pub fn with_config(mut self, config: DownloadConfig) -> Self {
        self.config = config;
        self
    }

    /// Enable partitioned downloads with target path
    #[must_use]
    pub fn with_partitions(mut self, target_path: impl AsRef<Path>) -> Self {
        self.partition_manager = Some(PartitionManager::new(self.config.clone(), target_path));
        self
    }

    /// Execute the download and return a stream of chunks.
    pub fn execute_download(mut self) -> DownloadStream {
        if let Some(offset) = self.resume_from {
            let range_value = format!("bytes={offset}-");
            if let Ok(header_value) = HeaderValue::from_str(&range_value) {
                self.headers.insert(http::header::RANGE, header_value);
            }
            // Silently skip invalid range header rather than panicking
        }

        // Parse URL with proper error handling
        let url = match Url::parse(&self.url) {
            Ok(url) => url,
            Err(e) => {
                // Return error stream using bad_chunk pattern
                return AsyncStream::with_channel(move |sender| {
                    use ystream::emit;
                    emit!(
                        sender,
                        HttpBodyChunk {
                            data: Bytes::from(format!("Invalid URL: {e}")),
                            offset: 0,
                            is_final: true,
                            timestamp: Instant::now(),
                        }
                    );
                });
            }
        };

        let request = HttpRequest::new(
            self.method(),
            url,
            Some(self.headers.clone()),
            None,
            Some(std::time::Duration::from_secs(30)),
        );

        // Execute the request and get the response
        let response = self.client.execute(request);

        // Convert response to properly initialized body stream using correct blocking pattern
        AsyncStream::with_channel(move |sender| {
            use ystream::emit;

            // Extract body stream from response
            let body_stream = response.into_body_stream();

            // Use correct blocking iterator pattern - no try_next() infinite loop
            for body_chunk in body_stream {
                // Emit the chunk
                emit!(sender, body_chunk);
            }
        })
    }

    /// New partitioned download implementation
    fn execute_partitioned(&self) -> DownloadStream {
        let manager = self.partition_manager.as_ref().unwrap().clone();
        let client = self.client.clone();
        let url = self.url.clone();
        let config = self.config.clone();

        partitioned_download::execute_partitioned(client, url, manager, config)
    }

    /// Keep existing single download for backward compatibility
    fn execute_single(self) -> DownloadStream {
        // Existing implementation unchanged
        self.execute_download()
    }
}

impl HttpOperation for DownloadOperation {
    type Output = DownloadStream;

    fn execute(&self) -> Self::Output {
        let partition_count = self.config.partition_count.unwrap_or(1);
        let has_partition_manager = self.partition_manager.is_some();

        println!(
            "🔧 DEBUG: DownloadOperation.execute() - partition_count: {partition_count}, has_partition_manager: {has_partition_manager}"
        );

        if partition_count <= 1 || !has_partition_manager {
            if partition_count > 1 && !has_partition_manager {
                println!(
                    "⚠️  WARNING: Partitioned download requested (count: {partition_count}) but partition_manager is None - falling back to single download"
                );
            }
            // Use existing single-file download path
            let op = self.clone();
            op.execute_single()
        } else {
            println!("🔧 DEBUG: Using partitioned download path with {partition_count} partitions");
            // Use new partitioned download path
            self.execute_partitioned()
        }
    }

    fn method(&self) -> Method {
        Method::GET
    }

    fn url(&self) -> &str {
        &self.url
    }
}

// Manually implement Clone because of HttpClient
impl Clone for DownloadOperation {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            url: self.url.clone(),
            headers: self.headers.clone(),
            resume_from: self.resume_from,
            partition_manager: self.partition_manager.clone(),
            config: self.config.clone(),
        }
    }
}
