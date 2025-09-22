//! Download Operations Module - File downloads with progress, resume, and throttling

use http::{HeaderMap, HeaderName, HeaderValue, Method};
use ystream::AsyncStream;
use bytes::Bytes;
use std::time::Instant;
use std::path::Path;
use url::Url;

use crate::{
    client::HttpClient, http::request::HttpRequest, operations::HttpOperation,
    http::response::HttpBodyChunk,
    operations::{
        download_config::DownloadConfig,
        partition_manager::PartitionManager,
        partitioned_download,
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
                    emit!(sender, HttpBodyChunk {
                        data: Bytes::from(format!("Invalid URL: {e}")),
                        offset: 0,
                        is_final: true,
                        timestamp: Instant::now(),
                    });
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
        
        // Convert response to properly initialized body stream using blocking pattern
        AsyncStream::with_channel(move |sender| {
            use ystream::emit;
            
            // Extract body stream from response
            let body_stream = response.into_body_stream();
            let backoff = crossbeam_utils::Backoff::new();
            
            // Use blocking pattern to ensure chunks are properly received
            loop {
                if let Some(body_chunk) = body_stream.try_next() {
                    // Emit the chunk
                    emit!(sender, body_chunk.clone());
                    backoff.reset();
                    
                    // Check if this is the final chunk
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
        
        println!("🔧 DEBUG: DownloadOperation.execute() - partition_count: {}, has_partition_manager: {}", 
                 partition_count, has_partition_manager);
        
        if partition_count <= 1 || !has_partition_manager {
            if partition_count > 1 && !has_partition_manager {
                println!("⚠️  WARNING: Partitioned download requested (count: {}) but partition_manager is None - falling back to single download", partition_count);
            }
            // Use existing single-file download path
            let op = self.clone();
            op.execute_single()
        } else {
            println!("🔧 DEBUG: Using partitioned download path with {} partitions", partition_count);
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


