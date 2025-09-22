//! Partition Downloader - Core async partition download logic
//!
//! This module implements streaming download of individual partitions with
//! resume capability and incremental .part file writing following H2/H3 patterns.

use crate::{
    client::HttpClient,
    http::{request::HttpRequest, response::HttpBodyChunk},
    operations::partition_manager::ByteRange,
};

use http::{HeaderMap, HeaderValue, Method};
use tokio::{sync::mpsc, io::AsyncWriteExt};
use std::path::Path;
use url::Url;


/// Downloads a single partition using H2/H3 adapter pattern
///
/// This function implements the core partition download logic with:
/// - HTTP Range header for specific byte ranges
/// - Resume capability by checking existing .part file size
/// - Incremental writing to .part files
/// - Immediate stream processing within spawned task
///
/// # Errors
/// Returns error string if:
/// - File I/O operations fail (metadata read, file open, write, flush)
/// - HTTP request fails or URL parsing fails
/// - Range header creation fails
/// - Channel communication fails
pub async fn stream_partition(
    partition_id: u8,
    range: ByteRange,
    client: HttpClient,
    url: String,
    part_file_path: impl AsRef<Path>,
    chunk_sender: mpsc::Sender<PartitionChunk>,
) -> Result<(), String> {
    let part_path = part_file_path.as_ref().to_path_buf();
    
    println!("🔧 DEBUG: stream_partition {} starting - range: {}-{}, file: {:?}", 
             partition_id, range.start, range.end, part_path);
    
    // Check existing file and calculate adjusted range
    let Some(adjusted_start) = check_existing_file(&part_path, &range, partition_id, &chunk_sender).await? else {
        println!("🔧 DEBUG: stream_partition {} already complete", partition_id);
        return Ok(()); // Already complete
    };
    
    // Create HTTP request with range headers
    let request = create_range_request(&url, adjusted_start, range.end, partition_id, &chunk_sender)?;
    
    // Execute request and get stream
    let response = client.execute(request);
    let stream = response.into_body_stream();
    
    // Open file for writing
    let mut file = open_part_file(&part_path, partition_id, &chunk_sender).await?;
    
    // Process the stream
    process_partition_stream(
        stream,
        &mut file,
        adjusted_start,
        range.end,
        partition_id,
        &chunk_sender,
    ).await
}

/// Check existing .part file and calculate adjusted start position
async fn check_existing_file(
    part_path: &Path,
    range: &ByteRange,
    partition_id: u8,
    chunk_sender: &mpsc::Sender<PartitionChunk>,
) -> Result<Option<u64>, String> {
    let existing_size = if tokio::fs::try_exists(part_path).await.unwrap_or(false) {
        match tokio::fs::metadata(part_path).await {
            Ok(metadata) => metadata.len(),
            Err(e) => {
                let _ = chunk_sender.try_send(PartitionChunk::Error {
                    partition_id,
                    error: format!("Failed to read part file metadata: {e}"),
                });
                return Err(e.to_string());
            }
        }
    } else {
        0
    };
    
    let adjusted_start = range.start + existing_size;
    if adjusted_start > range.end {
        // Part file is already complete
        let _ = chunk_sender.try_send(PartitionChunk::Complete { partition_id });
        return Ok(None);
    }
    
    Ok(Some(adjusted_start))
}

/// Create HTTP request with range headers
fn create_range_request(
    url: &str,
    start: u64,
    end: u64,
    partition_id: u8,
    chunk_sender: &mpsc::Sender<PartitionChunk>,
) -> Result<HttpRequest, String> {
    // Create Range header
    let mut headers = HeaderMap::new();
    let range_header = format!("bytes={start}-{end}");
    if let Ok(header_value) = HeaderValue::from_str(&range_header) {
        headers.insert(http::header::RANGE, header_value);
    } else {
        let _ = chunk_sender.try_send(PartitionChunk::Error {
            partition_id,
            error: "Invalid range header".to_string(),
        });
        return Err("Invalid range header".to_string());
    }
    
    // Parse URL
    let parsed_url = match Url::parse(url) {
        Ok(url) => url,
        Err(e) => {
            let _ = chunk_sender.try_send(PartitionChunk::Error {
                partition_id,
                error: format!("Invalid URL: {e}"),
            });
            return Err(format!("Invalid URL: {e}"));
        }
    };
    
    Ok(HttpRequest::new(
        Method::GET,
        parsed_url,
        Some(headers),
        None,
        Some(std::time::Duration::from_secs(30)),
    ))
}

/// Open part file for writing
async fn open_part_file(
    part_path: &Path,
    partition_id: u8,
    chunk_sender: &mpsc::Sender<PartitionChunk>,
) -> Result<tokio::fs::File, String> {
    match tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(part_path)
        .await
    {
        Ok(file) => Ok(file),
        Err(e) => {
            let _ = chunk_sender.try_send(PartitionChunk::Error {
                partition_id,
                error: format!("Failed to open part file: {e}"),
            });
            Err(e.to_string())
        }
    }
}

/// Process the partition stream and write to file
async fn process_partition_stream(
    stream: ystream::AsyncStream<HttpBodyChunk>,
    file: &mut tokio::fs::File,
    adjusted_start: u64,
    range_end: u64,
    partition_id: u8,
    chunk_sender: &mpsc::Sender<PartitionChunk>,
) -> Result<(), String> {
    let mut bytes_written = 0u64;
    let total_expected = range_end - adjusted_start + 1;
    
    // Use proper async stream consumption pattern
    while let Some(chunk) = stream.next().await {
        let chunk_data = chunk.data.clone();
        let chunk_size = chunk_data.len() as u64;
        
        // Write chunk to .part file incrementally
        if let Err(e) = file.write_all(&chunk_data).await {
            let _ = chunk_sender.try_send(PartitionChunk::Error {
                partition_id,
                error: format!("Failed to write to part file: {e}"),
            });
            return Err(e.to_string());
        }
        
        bytes_written += chunk_size;
        
        // Send chunk through channel for processing
        let partition_chunk = PartitionChunk::Data {
            partition_id,
            data: chunk_data,
            offset: adjusted_start + bytes_written - chunk_size,
            is_final: bytes_written >= total_expected,
        };
        
        if chunk_sender.try_send(partition_chunk).is_err() {
            // Channel closed, stop download
            break;
        }
        
        // Check if partition is complete
        if bytes_written >= total_expected {
            println!("🔧 DEBUG: stream_partition {} completed - wrote {} bytes", partition_id, bytes_written);
            let _ = chunk_sender.try_send(PartitionChunk::Complete { partition_id });
            break;
        }
    }
    
    // Send completion if we got here without reaching total_expected
    println!("🔧 DEBUG: stream_partition {} completed (fallback path)", partition_id);
    let _ = chunk_sender.try_send(PartitionChunk::Complete { partition_id });
    
    // Ensure file is flushed
    if let Err(e) = file.flush().await {
        let _ = chunk_sender.try_send(PartitionChunk::Error {
            partition_id,
            error: format!("Failed to flush part file: {e}"),
        });
        return Err(e.to_string());
    }
    
    Ok(())
}

/// Partition chunk data for streaming through channels
#[derive(Debug, Clone)]
pub enum PartitionChunk {
    /// Data chunk from a specific partition
    Data {
        partition_id: u8,
        data: bytes::Bytes,
        offset: u64,
        is_final: bool,
    },
    /// Partition download completed
    Complete {
        partition_id: u8,
    },
    /// Partition download failed
    Error {
        partition_id: u8,
        error: String,
    },
}

impl PartitionChunk {
    /// Convert to `HttpBodyChunk` for compatibility with existing streams
    pub fn to_body_chunk(&self) -> Option<HttpBodyChunk> {
        match self {
            PartitionChunk::Data { data, offset, is_final, .. } => {
                Some(HttpBodyChunk::new(data.clone(), *offset, *is_final))
            }
            _ => None,
        }
    }
    
    /// Get partition ID for this chunk
    pub fn partition_id(&self) -> u8 {
        match self {
            PartitionChunk::Data { partition_id, .. } |
            PartitionChunk::Complete { partition_id } |
            PartitionChunk::Error { partition_id, .. } => *partition_id,
        }
    }
    
    /// Check if this chunk indicates completion
    pub fn is_complete(&self) -> bool {
        matches!(self, PartitionChunk::Complete { .. })
    }
    
    /// Check if this chunk indicates an error
    pub fn is_error(&self) -> bool {
        matches!(self, PartitionChunk::Error { .. })
    }
}

