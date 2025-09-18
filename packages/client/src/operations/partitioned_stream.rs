//! Partitioned download stream using ystream `AsyncStream` for real-time progress updates

use std::sync::Arc;
use std::time::Instant;
use bytes::Bytes;
use dashmap::DashMap;
use ystream::{AsyncStream, emit};
use ystream::prelude::MessageChunk;

use crate::{
    http::response::HttpBodyChunk,
    operations::{
        download_config::DownloadConfig,
        partition_manager::{PartitionManager, ByteRange},
        progress_tracker::ProgressTracker,
    },
    client::HttpClient,
    error::HttpError,
};

/// `AsyncStream` wrapper for partitioned downloads with real-time progress
pub struct PartitionedDownloadStream {
    client: HttpClient,
    url: String,
    config: DownloadConfig,
    #[allow(dead_code)]
    partition_manager: PartitionManager,
}

impl PartitionedDownloadStream {
    /// Create a new partitioned download stream
    #[must_use] 
    pub fn new(
        client: HttpClient,
        url: String,
        config: DownloadConfig,
        partition_manager: PartitionManager,
    ) -> Self {
        Self {
            client,
            url,
            config,
            partition_manager,
        }
    }

    /// Execute partitioned download and return `AsyncStream`
    #[must_use] 
    pub fn execute(self) -> AsyncStream<HttpBodyChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let progress_tracker = Arc::new(ProgressTracker::new());
            let partition_states = Arc::new(DashMap::new());
            
            // Get content length for total size tracking
            let total_size = self.get_content_length().ok();

            // Create partitions based on content length
            let partitions = match self.create_partitions(total_size) {
                Ok(parts) => parts,
                Err(e) => {
                    emit!(sender, HttpBodyChunk::bad_chunk(format!("Failed to create partitions: {e}")));
                    return;
                }
            };

            // Download each partition concurrently
            for (index, partition) in partitions.into_iter().enumerate() {
                let client = self.client.clone();
                let url = self.url.clone();
                let sender_clone = sender.clone();
                let progress_tracker_clone = Arc::clone(&progress_tracker);
                let partition_states_clone = Arc::clone(&partition_states);
                
                // Spawn task for this partition - don't try to join them
                std::thread::spawn(move || {
                    Self::download_partition(
                        client,
                        url,
                        partition,
                        u8::try_from(index).unwrap_or(0), // Fallback to 0 if conversion fails
                        sender_clone,
                        progress_tracker_clone,
                        partition_states_clone,
                        total_size,
                    );
                });
            }

            // Note: In a streaming architecture, we don't wait for all partitions to complete here
            // The final chunk will be emitted by the last partition to finish
        })
    }

    /// Download a single partition
    fn download_partition(
        client: HttpClient,
        url: String,
        partition: ByteRange,
        partition_index: u8,
        sender: ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
        progress_tracker: Arc<ProgressTracker>,
        partition_states: Arc<DashMap<u8, u64>>,
        _total_size: Option<u64>,
    ) {
        // Create range request for this partition
        let mut headers = http::HeaderMap::new();
        let range_header = format!("bytes={}-{}", partition.start, partition.end);
        if let Ok(header_value) = http::HeaderValue::from_str(&range_header) {
            headers.insert(http::header::RANGE, header_value);
        }

        // Create request
        let parsed_url = match url::Url::parse(&url) {
            Ok(url) => url,
            Err(e) => {
                emit!(sender, HttpBodyChunk::bad_chunk(format!("Invalid URL: {e}")));
                return;
            }
        };

        let request = crate::http::request::HttpRequest::new(
            http::Method::GET,
            parsed_url,
            Some(headers),
            None,
            Some(std::time::Duration::from_secs(30)),
        );

        // Execute request and stream chunks
        let response = client.execute(request);
        let stream = response.into_body_stream();
        
        let mut partition_offset = 0u64;
        partition_states.insert(partition_index, 0);

        for chunk in stream {
            let chunk_size = chunk.data.len() as u64;
            
            // Calculate global offset for this chunk
            let global_offset = partition.start + partition_offset;
            
            // Update partition progress
            partition_offset += chunk_size;
            partition_states.insert(partition_index, partition_offset);
            
            // Update global progress tracker
            progress_tracker.update_partition_progress(partition_index, partition_offset);
            
            // Emit chunk with global offset
            let body_chunk = HttpBodyChunk {
                data: chunk.data.clone(),
                offset: global_offset,
                is_final: global_offset + chunk_size >= partition.end,
                timestamp: chunk.timestamp,
            };
            
            if let Err(_) = sender.try_send(body_chunk) {
                // Channel closed, stop downloading
                break;
            }
            
            // Check if partition is complete
            if global_offset + chunk_size >= partition.end {
                break;
            }
        }
    }

    /// Get content length using HEAD request
    fn get_content_length(&self) -> Result<u64, HttpError> {
        // Parse URL for HEAD request
        let parsed_url = url::Url::parse(&self.url)
            .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

        // Create HEAD request
        let request = crate::http::request::HttpRequest::new(
            http::Method::HEAD,
            parsed_url,
            Some(http::HeaderMap::new()),
            None,
            Some(std::time::Duration::from_secs(10)),
        );

        // Execute HEAD request
        let response = self.client.execute(request);
        let headers = response.headers();

        // Extract content-length from headers
        for header in &headers {
            if header.name.as_str().to_lowercase() == "content-length"
                && let Ok(header_str) = header.value.to_str()
                    && let Ok(content_length) = header_str.parse::<u64>() {
                        return Ok(content_length);
                    }
        }

        // If no content-length header found, return error
        Err(crate::error::request("No content-length header found".to_string()))
    }

    /// Create partitions based on content length
    fn create_partitions(&self, content_length: Option<u64>) -> Result<Vec<ByteRange>, HttpError> {
        let partition_count = self.config.resolve_partition_count(content_length);
        let total_size = content_length.unwrap_or(1024 * 1024); // Default size if unknown
        
        let mut partitions = Vec::new();
        let partition_size = total_size / partition_count as u64;
        
        for i in 0..partition_count {
            let start = i as u64 * partition_size;
            let end = if i == partition_count - 1 {
                total_size - 1
            } else {
                (i as u64 + 1) * partition_size - 1
            };
            
            let size = end - start + 1;
            partitions.push(ByteRange { start, end, size });
        }
        
        Ok(partitions)
    }
}

/// Implement `MessageChunk` for `HttpBodyChunk` to support .`collect()`
impl MessageChunk for PartitionedChunk {
    fn bad_chunk(error: String) -> Self {
        PartitionedChunk::Error(error)
    }

    fn is_error(&self) -> bool {
        matches!(self, PartitionedChunk::Error(_))
    }

    fn error(&self) -> Option<&str> {
        match self {
            PartitionedChunk::Error(msg) => Some(msg),
            _ => None,
        }
    }
}

/// Chunk type for partitioned downloads
#[derive(Debug, Clone)]
pub enum PartitionedChunk {
    /// Data chunk with partition info
    Data {
        data: Bytes,
        partition_id: u8,
        global_offset: u64,
        is_final: bool,
        timestamp: Instant,
    },
    /// Progress update
    Progress {
        total_downloaded: u64,
        total_size: Option<u64>,
        partition_progress: Vec<(u8, u64)>,
        timestamp: Instant,
    },
    /// Error occurred
    Error(String),
    /// Download complete
    Complete,
}

impl Default for PartitionedChunk {
    fn default() -> Self {
        PartitionedChunk::Progress {
            total_downloaded: 0,
            total_size: None,
            partition_progress: Vec::new(),
            timestamp: Instant::now(),
        }
    }
}

impl PartitionedChunk {
    /// Get data bytes if this is a data chunk
    pub fn data(&self) -> Option<&Bytes> {
        match self {
            PartitionedChunk::Data { data, .. } => Some(data),
            _ => None,
        }
    }

    /// Check if this chunk is final for its partition
    pub fn is_final(&self) -> bool {
        match self {
            PartitionedChunk::Data { is_final, .. } => *is_final,
            PartitionedChunk::Complete => true,
            _ => false,
        }
    }

    /// Get timestamp when chunk was created
    pub fn timestamp(&self) -> Instant {
        match self {
            PartitionedChunk::Data { timestamp, .. } => *timestamp,
            PartitionedChunk::Progress { timestamp, .. } => *timestamp,
            PartitionedChunk::Complete => Instant::now(),
            PartitionedChunk::Error(_) => Instant::now(),
        }
    }

    /// Get partition ID if applicable
    pub fn partition_id(&self) -> Option<u8> {
        match self {
            PartitionedChunk::Data { partition_id, .. } => Some(*partition_id),
            _ => None,
        }
    }

    /// Get global offset for this chunk
    pub fn global_offset(&self) -> Option<u64> {
        match self {
            PartitionedChunk::Data { global_offset, .. } => Some(*global_offset),
            _ => None,
        }
    }

    /// Get progress information if this is a progress chunk
    pub fn progress_info(&self) -> Option<(u64, Option<u64>)> {
        match self {
            PartitionedChunk::Progress { total_downloaded, total_size, .. } => Some((*total_downloaded, *total_size)),
            _ => None,
        }
    }
}