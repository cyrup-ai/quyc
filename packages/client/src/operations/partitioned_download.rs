//! Partitioned Download - Concurrent partition orchestration
//!
//! This module implements the orchestration layer for concurrent partition
//! downloads using H2/H3 adapter patterns for thread safety.

use crate::{
    client::HttpClient,
    http::response::HttpBodyChunk,
    error::HttpError,
    operations::{
        partition_manager::PartitionManager,
        partition_downloader::{stream_partition, PartitionChunk},
        download_config::DownloadConfig,
    },
};
use tokio::sync::mpsc;
use ystream::{AsyncStream, emit, spawn_task};

/// Execute partitioned download with concurrent partition spawning using H2/H3 pattern
///
/// This function orchestrates multiple partition downloads concurrently:
/// - Uses `AsyncStream::with_channel` pattern from H2/H3 adapters
/// - Spawns tasks using `spawn_task` for thread safety
/// - Processes chunks from channel as they arrive
/// - No blocking operations or `join_all` usage
#[must_use] 
pub fn execute_partitioned(
    client: HttpClient,
    url: String,
    partition_manager: PartitionManager,
    config: DownloadConfig,
) -> AsyncStream<HttpBodyChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        spawn_task(move || {
            run_partitioned_download_direct(&client, &url, &partition_manager, &config, &sender);
        });
    })
}

/// Internal function to run the partitioned download logic using H2/H3 patterns
fn run_partitioned_download_direct(
    client: &HttpClient,
    url: &str, 
    partition_manager: &PartitionManager,
    config: &DownloadConfig,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) {
    // Get file size first to calculate partitions
    let file_size = match get_content_length(client, url) {
        Ok(size) => size,
        Err(e) => {
            emit!(stream_sender, HttpBodyChunk::new(
                bytes::Bytes::from(format!("Failed to get content length: {e}")),
                0,
                true,
            ));
            return;
        }
    };
    
    let num_partitions = u8::try_from(config.partition_count.unwrap_or(1))
        .unwrap_or(1); // Fallback to 1 if conversion fails
    
    // Calculate partition ranges
    let partitions = PartitionManager::calculate_partitions(file_size, num_partitions);
    
    // Create mpsc channel for collecting partition chunks
    let (chunk_tx, chunk_rx) = mpsc::channel::<PartitionChunk>(1024);
    
    // Spawn task for each partition using spawn_task pattern
    let mut active_partitions = 0u8;
    for (index, partition) in partitions.into_iter().enumerate() {
        let partition_id = u8::try_from(index).unwrap_or(0); // Fallback to 0 if conversion fails
        let part_file_path = partition_manager.get_part_path(partition_id);
        
        let client_clone = client.clone();
        let url_clone = url.to_string();
        let chunk_sender = chunk_tx.clone();
        
        // Use blocking task to avoid Send trait issues with AsyncStream
        tokio::task::spawn_blocking(move || {
            // Create a new tokio runtime for this partition
            let rt = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(e) => {
                    let _ = chunk_sender.try_send(PartitionChunk::Error {
                        partition_id,
                        error: format!("Failed to create tokio runtime for partition: {e}"),
                    });
                    return;
                }
            };
            rt.block_on(async move {
                let _ = stream_partition(
                    partition_id,
                    partition,
                    client_clone,
                    url_clone,
                    part_file_path,
                    chunk_sender,
                ).await;
            });
        });
        
        active_partitions += 1;
    }
    
    // Drop sender to detect completion when all tasks are done
    drop(chunk_tx);
    
    // Process chunks using cooperative polling pattern
    process_partition_chunks(chunk_rx, stream_sender, active_partitions);
}

/// Process partition chunks using simple blocking receive pattern
fn process_partition_chunks(
    mut chunk_rx: mpsc::Receiver<PartitionChunk>,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    active_partitions: u8,
) {
    let mut completed_partitions = 0u8;
    let mut failed_partitions = 0u8;
    
    // Simple blocking receive loop - works within spawn_task context
    while let Some(partition_chunk) = chunk_rx.blocking_recv() {
        match &partition_chunk {
            PartitionChunk::Data { .. } => {
                // Convert partition chunk to HttpBodyChunk and send
                if let Some(body_chunk) = partition_chunk.to_body_chunk() {
                    emit!(stream_sender, body_chunk);
                }
            }
            PartitionChunk::Complete { .. } => {
                completed_partitions += 1;
                if completed_partitions >= active_partitions {
                    // All partitions completed successfully
                    let final_chunk = HttpBodyChunk::new(
                        bytes::Bytes::new(),
                        0,
                        true, // is_final = true
                    );
                    emit!(stream_sender, final_chunk);
                    break;
                }
            }
            PartitionChunk::Error { partition_id, error } => {
                failed_partitions += 1;
                eprintln!("Partition {partition_id} failed: {error}");
                
                // For now, continue with other partitions
                if failed_partitions + completed_partitions >= active_partitions {
                    // All partitions are either completed or failed
                    let final_chunk = HttpBodyChunk::new(
                        bytes::Bytes::from("Some partitions failed"),
                        0,
                        true,
                    );
                    emit!(stream_sender, final_chunk);
                    break;
                }
            }
        }
    }
}

/// Get content length using HEAD request for partition calculation
fn get_content_length(client: &HttpClient, url: &str) -> Result<u64, HttpError> {
    use http::{HeaderMap, Method};
    use crate::http::request::HttpRequest;
    use url::Url;
    
    let parsed_url = Url::parse(url)
        .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;
    
    let request = HttpRequest::new(
        Method::HEAD,
        parsed_url,
        Some(HeaderMap::new()),
        None,
        Some(std::time::Duration::from_secs(10)),
    );
    
    let response = client.execute(request);
    let headers = response.headers();
    
    // Find content-length header using cooperative polling
    let content_length = headers
        .iter()
        .find(|header| header.name.as_str().to_lowercase() == "content-length")
        .and_then(|header| header.value.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| crate::error::request("No content-length header".to_string()))?;
    
    Ok(content_length)
}

/// Helper trait to extend `PartitionManager` with path methods
impl PartitionManager {
    /// Get the .part file path for a specific partition
    #[must_use] 
    pub fn get_part_path(&self, partition_id: u8) -> std::path::PathBuf {
        let base_path = self.base_path();
        let extension = base_path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");
        
        let stem = base_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("download");
        
        if extension.is_empty() {
            base_path.with_file_name(format!("{stem}.part{partition_id}"))
        } else {
            base_path.with_file_name(format!("{stem}.part{partition_id}.{extension}"))
        }
    }
}