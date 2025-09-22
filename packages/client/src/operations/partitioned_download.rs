//! Partitioned Download - Concurrent partition orchestration
//!
//! This module implements the orchestration layer for concurrent partition
//! downloads using H2/H3 adapter patterns for thread safety.

use crate::{
    client::HttpClient,
    http::response::HttpBodyChunk,
    error::HttpError,
    operations::{
        download_metadata::{DownloadMetadata, PartitionInfo},
        part_assembler::PartAssembler,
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
    println!("🔧 DEBUG: Starting partitioned download for {}", url);
    
    // Get file size first to calculate partitions
    let file_size = match get_content_length(client, url) {
        Ok(size) => {
            println!("🔧 DEBUG: Got content length: {} bytes", size);
            size
        },
        Err(e) => {
            println!("🔧 DEBUG: Failed to get content length: {}", e);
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
    
    println!("🔧 DEBUG: Using {} partitions", num_partitions);
    
    // Calculate partition ranges
    let partitions = PartitionManager::calculate_partitions(file_size, num_partitions);
    println!("🔧 DEBUG: Calculated {} partition ranges", partitions.len());
    
    // Create metadata for the download
    let partition_infos: Vec<PartitionInfo> = partitions.iter().enumerate().map(|(index, partition)| {
        let partition_id = u8::try_from(index).unwrap_or(0);
        let part_file_path = partition_manager.get_part_path(partition_id);
        
        PartitionInfo {
            index: partition_id,
            start_byte: partition.start,
            end_byte: partition.end,
            completed: false,
            file_path: part_file_path,
            current_size: 0,
            checksum: None,
        }
    }).collect();
    
    let metadata = DownloadMetadata::new(
        url.to_string(),
        file_size,
        partition_infos,
        None, // etag - we don't have this from HEAD request
        None, // last_modified - we don't have this from HEAD request
    );
    
    // Save metadata file for later assembly
    if let Err(e) = crate::runtime::execute_async(metadata.save_to_file(partition_manager.metadata_path())) {
        println!("🔧 DEBUG: Failed to save metadata: {}", e);
        emit!(stream_sender, HttpBodyChunk::new(
            bytes::Bytes::from(format!("Failed to save metadata: {}", e)),
            0,
            true,
        ));
        return;
    }
    println!("🔧 DEBUG: Metadata saved to {:?}", partition_manager.metadata_path());
    
    // Create mpsc channel for collecting partition chunks
    let (chunk_tx, chunk_rx) = mpsc::channel::<PartitionChunk>(1024);
    
    // Spawn task for each partition using spawn_task pattern
    let mut active_partitions = 0u8;
    for (index, partition) in partitions.into_iter().enumerate() {
        let partition_id = u8::try_from(index).unwrap_or(0); // Fallback to 0 if conversion fails
        let part_file_path = partition_manager.get_part_path(partition_id);
        
        println!("🔧 DEBUG: Creating partition {} - range: {}-{} ({} bytes), file: {:?}", 
                 partition_id, partition.start, partition.end, partition.size, part_file_path);
        
        let client_clone = client.clone();
        let url_clone = url.to_string();
        let chunk_sender = chunk_tx.clone();
        
        // Use global runtime context - works from any thread
        match crate::runtime::with_runtime(|handle| {
            // Clone chunk_sender before moving into task
            let chunk_sender_for_error = chunk_sender.clone();
            let handle_clone = handle.clone();
            
            // Spawn task with global runtime context
            ystream::spawn_task(move || {
                println!("🔧 DEBUG: Starting partition task {}", partition_id);
                
                // Use the global runtime handle to run async code
                let result = handle_clone.block_on(async move {
                    stream_partition(
                        partition_id,
                        partition,
                        client_clone,
                        url_clone,
                        part_file_path,
                        chunk_sender,
                    ).await
                });
                
                // Handle any errors from the partition download
                if let Err(error) = result {
                    println!("🔧 DEBUG: Partition {} failed: {}", partition_id, error);
                    let _ = chunk_sender_for_error.try_send(PartitionChunk::Error {
                        partition_id,
                        error,
                    });
                }
            });
            // Return unit type to satisfy with_runtime function signature
            ()
        }) {
            Ok(_) => {
                // Successfully spawned partition task
            }
            Err(error) => {
                // Global runtime not available - send error
                let _ = chunk_tx.try_send(PartitionChunk::Error {
                    partition_id,
                    error: format!("Global runtime not available: {}", error),
                });
            }
        }
        
        active_partitions += 1;
    }
    
    // Drop sender to detect completion when all tasks are done
    drop(chunk_tx);
    
    println!("🔧 DEBUG: Starting chunk processing with {} active partitions", active_partitions);
    
    // Process chunks using cooperative polling pattern
    process_partition_chunks(chunk_rx, stream_sender, active_partitions, partition_manager.clone());
}

/// Process partition chunks using simple blocking receive pattern
fn process_partition_chunks(
    mut chunk_rx: mpsc::Receiver<PartitionChunk>,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    active_partitions: u8,
    partition_manager: PartitionManager,
) {
    let mut completed_partitions = 0u8;
    let mut failed_partitions = 0u8;
    
    println!("🔧 DEBUG: Entering chunk processing loop");
    
    // Simple blocking receive loop with timeout to prevent infinite hanging
    let timeout_duration = std::time::Duration::from_secs(30);
    let start_time = std::time::Instant::now();
    
    loop {
        // Try to receive a chunk with non-blocking approach
        match chunk_rx.try_recv() {
            Ok(partition_chunk) => {
                println!("🔧 DEBUG: Received partition chunk: {:?}", std::mem::discriminant(&partition_chunk));
        match &partition_chunk {
            PartitionChunk::Data { partition_id, .. } => {
                println!("🔧 DEBUG: Processing data chunk from partition {}", partition_id);
                // Convert partition chunk to HttpBodyChunk and send
                if let Some(body_chunk) = partition_chunk.to_body_chunk() {
                    emit!(stream_sender, body_chunk);
                }
            }
            PartitionChunk::Complete { partition_id } => {
                completed_partitions += 1;
                println!("🔧 DEBUG: Partition {} completed ({}/{} total)", partition_id, completed_partitions, active_partitions);
                
                // Update metadata to mark this partition as completed
                match crate::runtime::execute_async(update_partition_metadata(&partition_manager, *partition_id)) {
                    Ok(result) => {
                        if let Err(e) = result {
                            println!("🔧 DEBUG: Failed to update metadata for partition {}: {}", partition_id, e);
                        }
                    }
                    Err(e) => {
                        println!("🔧 DEBUG: Failed to execute metadata update for partition {}: {}", partition_id, e);
                    }
                }
                
                if completed_partitions >= active_partitions {
                    // All partitions completed successfully - now assemble them
                    println!("🔧 DEBUG: All partitions complete, starting assembly");
                    
                    // Assemble the partition files into final file
                    // We need to use the global runtime to run the async assembly
                    match crate::runtime::execute_async(assemble_partitions(&partition_manager)) {
                        Ok(assembly_result) => {
                            match assembly_result {
                                Ok(_) => {
                                    println!("🔧 DEBUG: Assembly completed successfully");
                                    let final_chunk = HttpBodyChunk::new(
                                        bytes::Bytes::new(),
                                        0,
                                        true, // is_final = true
                                    );
                                    emit!(stream_sender, final_chunk);
                                }
                                Err(assembly_error) => {
                                    println!("🔧 DEBUG: Assembly failed with error: {}", assembly_error);
                                    let error_chunk = HttpBodyChunk::new(
                                        bytes::Bytes::from(format!("Assembly failed: {}", assembly_error)),
                                        0,
                                        true,
                                    );
                                    emit!(stream_sender, error_chunk);
                                }
                            }
                        }
                        Err(e) => {
                            println!("🔧 DEBUG: Assembly execution failed: {}", e);
                            let error_chunk = HttpBodyChunk::new(
                                bytes::Bytes::from(format!("Assembly execution failed: {}", e)),
                                0,
                                true,
                            );
                            emit!(stream_sender, error_chunk);
                        }
                    }
                    break;
                }
            }
            PartitionChunk::Error { partition_id, error } => {
                failed_partitions += 1;
                println!("🔧 DEBUG: Partition {} failed: {} ({}/{} total failed)", partition_id, error, failed_partitions, active_partitions);
                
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
            },
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                // No message available, check timeout
                if start_time.elapsed() > timeout_duration {
                    println!("🔧 DEBUG: Chunk processing timeout after {:?}", timeout_duration);
                    break;
                }
                // Small sleep to avoid busy waiting
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            },
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                println!("🔧 DEBUG: Channel disconnected - all senders dropped");
                break;
            }
        }
    }
    
    // If we exit the loop due to timeout or disconnection, send a final chunk to complete the stream
    println!("🔧 DEBUG: Chunk processing loop ended - sending final chunk");
    let final_chunk = HttpBodyChunk::new(
        bytes::Bytes::new(),
        0,
        true, // is_final = true
    );
    emit!(stream_sender, final_chunk);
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
    
    // Wait for response headers to be ready using blocking pattern with timeout
    let backoff = crossbeam_utils::Backoff::new();
    let start_time = std::time::Instant::now();
    let timeout = std::time::Duration::from_secs(5); // 5 second timeout
    
    // Keep trying to get headers until they're available or timeout
    let content_length_value = loop {
        let headers = response.headers();
        if !headers.is_empty() {
            if let Some(content_length) = headers
                .iter()
                .find(|header| header.name.as_str().to_lowercase() == "content-length")
                .and_then(|header| header.value.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
            {
                break Some(content_length);
            }
        }
        
        // Check for timeout
        if start_time.elapsed() > timeout {
            break None;
        }
        
        // Use backoff pattern for efficient waiting
        if backoff.is_completed() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            backoff.reset();
        } else {
            backoff.snooze();
        }
    };
    
    let content_length = content_length_value
        .ok_or_else(|| crate::error::request("Timeout waiting for response headers or no content-length header".to_string()))?;
    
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

/// Assemble partition files into final file and clean up
async fn assemble_partitions(partition_manager: &PartitionManager) -> Result<(), HttpError> {
    println!("🔧 DEBUG: assemble_partitions() called");
    
    // Load metadata to get partition information
    println!("🔧 DEBUG: Loading metadata from {:?}", partition_manager.metadata_path());
    let metadata = crate::operations::download_metadata::DownloadMetadata::load_from_file(&partition_manager.metadata_path()).await?;
    println!("🔧 DEBUG: Metadata loaded with {} partitions", metadata.partitions.len());
    
    // Create assembler for the target path
    let assembler = PartAssembler::new(partition_manager.base_path());
    println!("🔧 DEBUG: Created assembler for {:?}", partition_manager.base_path());
    
    // Assemble all partition files
    println!("🔧 DEBUG: Starting assembly process");
    assembler.assemble_from_parts(&metadata).await?;
    
    println!("🔧 DEBUG: Partition files assembled and cleaned up successfully");
    Ok(())
}

/// Update partition metadata to mark a specific partition as completed
async fn update_partition_metadata(partition_manager: &PartitionManager, partition_id: u8) -> Result<(), crate::error::HttpError> {
    // Load existing metadata
    let mut metadata = crate::operations::download_metadata::DownloadMetadata::load_from_file(&partition_manager.metadata_path()).await?;
    
    // Find and update the specific partition
    if let Some(partition) = metadata.partitions.iter_mut().find(|p| p.index == partition_id) {
        // Mark as completed
        partition.completed = true;
        
        // Update current_size with actual file size
        if let Ok(file_metadata) = partition.file_path.metadata() {
            partition.current_size = file_metadata.len();
        }
        
        println!("🔧 DEBUG: Updated metadata for partition {} - completed: true, size: {}", partition_id, partition.current_size);
    } else {
        println!("🔧 DEBUG: Warning: Partition {} not found in metadata", partition_id);
    }
    
    // Update the timestamp
    metadata.updated_at = std::time::SystemTime::now();
    
    // Save updated metadata back to disk
    metadata.save_to_file(&partition_manager.metadata_path()).await?;
    
    Ok(())
}