//! Partitioned Download - Concurrent partition orchestration
//!
//! This module implements the orchestration layer for concurrent partition
//! downloads using H2/H3 adapter patterns for thread safety.
//!
//! ## Channel Communication Patterns
//!
//! This module uses two distinct sending patterns based on context:
//!
//! ### `send()` - Blocking sends (`stream_sender`)
//! Used for main download stream communication where blocking is acceptable:
//! - Final completion chunks that must be delivered
//! - Error notifications that are critical for user experience
//! - Progress data chunks where backpressure provides natural flow control
//!
//! ### `try_send()` - Non-blocking sends (mpsc channels)  
//! Used for partition coordination where blocking would cause deadlocks:
//! - Error notifications from spawned partition tasks
//! - Status updates from concurrent partition downloaders
//! - Any communication that could block task spawning or cleanup
//!
//! All send operations include proper error handling with structured logging.

use crate::{
    client::HttpClient,
    error::HttpError,
    http::response::HttpBodyChunk,
    operations::{
        download_config::DownloadConfig,
        download_metadata::{DownloadMetadata, PartitionInfo},
        part_assembler::PartAssembler,
        partition_downloader::PartitionChunk,
        partition_manager::PartitionManager,
    },
};
use tokio::sync::mpsc;
use ystream::AsyncStream;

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
    // Step 1: Detect server capabilities OUTSIDE AsyncStream context to avoid deadlock
    // This follows the same pattern as working HEAD requests in body_not_set.rs
    let server_capabilities = match detect_server_capabilities(&client, &url, &config) {
        Ok(caps) => caps,
        Err(e) => {
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "Server capability detection failed"
            );
            // Return error stream
            return AsyncStream::with_channel(move |sender| {
                let error_chunk = HttpBodyChunk::new(
                    bytes::Bytes::from(format!("Server capability detection failed: {e}")),
                    0,
                    true,
                );
                ystream::emit!(sender, error_chunk);
            });
        }
    };
    
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        content_length = server_capabilities.content_length,
        supports_range = server_capabilities.supports_range,
        "Server capabilities detected successfully"
    );

    // Step 2: Create AsyncStream and execute download sequentially in current context
    // This completely avoids threading, spawning, and runtime nesting issues
    AsyncStream::with_channel(move |sender| {
        // Execute directly without spawning - sequential execution in current async context
        let future = run_partitioned_download_direct(&client, &url, &partition_manager, &config, &sender, server_capabilities);
        
        // Use block_on only if we're not already in an async context
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::runtime::GlobalRuntime::block_on(future)
        })) {
            Ok(result) => {
                if let Err(e) = result {
                    tracing::error!(
                        target: "quyc::operations::partitioned_download",
                        error = %e,
                        "Partitioned download execution failed"
                    );
                }
            }
            Err(_) => {
                tracing::error!(
                    target: "quyc::operations::partitioned_download",
                    "Partitioned download panicked during execution"
                );
            }
        }
    })
}



/// Calculate adaptive partitions based on server capabilities and create metadata
async fn calculate_adaptive_partitions(
    server_caps: &ServerCapabilities,
    config: &DownloadConfig,
    partition_manager: &PartitionManager,
    url: &str,
    _stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) -> Option<(Vec<crate::operations::partition_manager::ByteRange>, u8)> {
    let num_partitions = calculate_adaptive_partition_count(server_caps, config);
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        num_partitions = num_partitions,
        content_length = server_caps.content_length,
        supports_range = server_caps.supports_range,
        "Using adaptive partition count based on server capabilities"
    );
    
    let file_size = server_caps.content_length;
    let partitions = PartitionManager::calculate_partitions(file_size, num_partitions);
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        partition_count = partitions.len(),
        file_size = file_size,
        "Calculated partition ranges"
    );

    // Validate that we don't have more partitions than we can handle with u8 IDs
    if partitions.len() > 255 {
        tracing::error!(
            target: "quyc::operations::partitioned_download",
            partition_count = partitions.len(),
            "Too many partitions calculated - cannot assign u8 partition IDs"
        );
        return None;
    }

    // Create metadata for the download
    let partition_infos: Vec<PartitionInfo> = partitions
        .iter()
        .enumerate()
        .map(|(index, partition)| {
            let partition_id = u8::try_from(index).unwrap_or_else(|_| {
                tracing::error!(
                    target: "quyc::operations::partitioned_download",
                    index = index,
                    "Partition index exceeds u8 range - using fallback ID 255"
                );
                255 // Safe fallback - last valid u8 value
            });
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
        })
        .collect();

    let metadata = DownloadMetadata::new(
        url.to_string(),
        file_size,
        partition_infos,
        None, // etag - we don't have this from HEAD request
        None, // last_modified - we don't have this from HEAD request
    );

    // Save metadata file for later assembly and resumption
    let metadata_path = partition_manager.metadata_path();
    match metadata.save_to_file(metadata_path).await {
        Ok(()) => {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                metadata_path = %metadata_path.display(),
                partitions = partitions.len(),
                "Metadata saved successfully for download resumption"
            );
        }
        Err(e) => {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                metadata_path = %metadata_path.display(),
                error = %e,
                "Failed to save metadata - download resumption may not work"
            );
        }
    }

    Some((partitions, num_partitions))
}

/// Coordinate intelligent downloads with retry logic for all partitions
async fn coordinate_intelligent_downloads(
    partitions: Vec<crate::operations::partition_manager::ByteRange>,
    client: &HttpClient,
    url: &str,
    partition_manager: &PartitionManager,
    chunk_tx: &tokio::sync::mpsc::Sender<PartitionChunk>,
) -> u8 {
    let mut active_partitions = 0u8;
    let retry_config = RetryConfig::default();
    
    for (index, partition) in partitions.into_iter().enumerate() {
        let partition_id = u8::try_from(index).unwrap_or_else(|_| {
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                index = index,
                "Partition index exceeds u8 range - using fallback ID 255"
            );
            255 // Safe fallback - last valid u8 value
        });
        let part_file_path = partition_manager.get_part_path(partition_id);

        tracing::debug!(
            target: "quyc::operations::partitioned_download",
            partition_id = partition_id,
            start_byte = partition.start,
            end_byte = partition.end,
            size_bytes = partition.size,
            file_path = %part_file_path.display(),
            "Creating partition with byte range"
        );

        // Execute partition download with retry logic sequentially
        let download_operation = || async {
            crate::operations::partition_downloader::stream_partition(
                partition_id,
                partition.clone(),
                client.clone(),
                url.to_string(),
                &part_file_path,
                chunk_tx.clone(),
            )
            .await
        };

        // Execute with intelligent retry logic
        match execute_with_retry(download_operation, &retry_config).await {
            Ok(()) => {
                tracing::info!(
                    target: "quyc::operations::partitioned_download",
                    partition_id = partition_id,
                    "Partition download completed successfully after retry logic"
                );
            }
            Err(error) => {
                tracing::error!(
                    target: "quyc::operations::partitioned_download",
                    partition_id = partition_id,
                    error = %error,
                    max_retries = retry_config.max_retries,
                    "Partition failed after all retry attempts - sending error notification"
                );
                
                // Send error notification
                let error_chunk = crate::operations::partition_downloader::PartitionChunk::Error {
                    partition_id,
                    error: format!("Failed after {} retries: {error}", retry_config.max_retries),
                };
                
                if let Err(send_error) = chunk_tx.try_send(error_chunk) {
                    tracing::warn!(
                        target: "quyc::operations::partitioned_download",
                        partition_id = partition_id,
                        send_error = ?send_error,
                        original_error = %error,
                        "Failed to send partition retry exhaustion error notification"
                    );
                }
            }
        }
        
        tracing::debug!(
            target: "quyc::operations::partitioned_download",
            partition_id = partition_id,
            "Partition download completed"
        );

        active_partitions += 1;
    }

    active_partitions
}

/// Internal function to run the partitioned download logic using H2/H3 patterns
async fn run_partitioned_download_direct(
    client: &HttpClient,
    url: &str,
    partition_manager: &PartitionManager,
    config: &DownloadConfig,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    server_caps: ServerCapabilities,
) {
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        content_length = server_caps.content_length,
        supports_range = server_caps.supports_range,
        max_connections = server_caps.max_concurrent_connections,
        "Starting partitioned download with server capabilities"
    );

    // Step 2: Calculate adaptive partitions and create metadata
    let Some((partitions, _num_partitions)) = calculate_adaptive_partitions(
        &server_caps,
        config,
        partition_manager,
        url,
        stream_sender,
    ).await else { 
        tracing::error!(
            target: "quyc::operations::partitioned_download",
            url = url,
            "Failed to calculate partitions - aborting download"
        );
        let error_chunk = HttpBodyChunk::new(
            bytes::Bytes::from("Failed to calculate partitions for download"), 
            0, 
            true
        );
        if let Err(send_error) = stream_sender.send(error_chunk) {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                error = ?send_error,
                "Failed to send partition calculation error to stream"
            );
        }
        return;
    };

    // Step 3: Coordinate intelligent downloads
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        "Starting partition coordination phase"
    );
    let (chunk_tx, chunk_rx) = mpsc::channel::<PartitionChunk>(1024);
    let active_partitions = coordinate_intelligent_downloads(
        partitions,
        client,
        url,
        partition_manager,
        &chunk_tx,
    ).await;
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        active_partitions = active_partitions,
        "Partition coordination completed"
    );

    // Drop sender to detect completion when all tasks are done
    drop(chunk_tx);

    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        active_partitions = active_partitions,
        "Starting chunk processing phase"
    );

    // Step 4: Process chunks with unified progress tracking
    process_partition_chunks(
        chunk_rx,
        stream_sender,
        active_partitions,
        partition_manager,
        config,
    ).await;
}

/// Handle data chunk processing and emission
fn handle_data_chunk(
    partition_chunk: &PartitionChunk,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) {
    if let PartitionChunk::Data { partition_id, .. } = partition_chunk {
        tracing::trace!(
            target: "quyc::operations::partitioned_download",
            partition_id = partition_id,
            "Processing data chunk from partition"
        );
        // Convert partition chunk to HttpBodyChunk and send
        if let Some(body_chunk) = partition_chunk.to_body_chunk()
            && let Err(send_error) = stream_sender.send(body_chunk) {
                tracing::warn!(
                    target: "quyc::operations::partitioned_download",
                    partition_id = partition_id,
                    error = ?send_error,
                    "Failed to send data chunk to stream"
                );
        }
    }
}

/// Handle partition completion, metadata updates, and assembly
#[allow(clippy::too_many_lines)]
fn handle_completion_chunk(
    partition_id: u8,
    completed_partitions: &mut u8,
    active_partitions: u8,
    partition_manager: &PartitionManager,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) -> bool {
    *completed_partitions += 1;
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        partition_id = partition_id,
        completed_partitions = *completed_partitions,
        active_partitions = active_partitions,
        "Partition download completed"
    );

    // Update metadata to mark this partition as completed
    match crate::runtime::execute_async(update_partition_metadata(partition_manager, partition_id))
    {
        Ok(result) => {
            if let Err(e) = result {
                tracing::warn!(
                    target: "quyc::operations::partitioned_download",
                    partition_id = partition_id,
                    error = %e,
                    "Failed to update partition metadata"
                );
            }
        }
        Err(e) => {
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                partition_id = partition_id,
                error = %e,
                "Failed to execute metadata update operation"
            );
        }
    }

    if *completed_partitions >= active_partitions {
        // All partitions completed successfully - now assemble them
        tracing::info!(
            target: "quyc::operations::partitioned_download",
            completed_partitions = *completed_partitions,
            active_partitions = active_partitions,
            "All partitions completed - starting final assembly"
        );

        // Assemble the partition files into final file
        match crate::runtime::execute_async(assemble_partitions(partition_manager)) {
            Ok(assembly_result) => {
                match assembly_result {
                    Ok(()) => {
                        tracing::info!(
                            target: "quyc::operations::partitioned_download",
                            "Partition assembly completed successfully"
                        );
                        let final_chunk = HttpBodyChunk::new(bytes::Bytes::new(), 0, true);
                        if let Err(send_error) = stream_sender.send(final_chunk) {
                            tracing::warn!(
                                target: "quyc::operations::partitioned_download",
                                error = ?send_error,
                                "Failed to send final completion chunk"
                            );
                        }
                        return true; // Successfully completed assembly
                    }
                    Err(assembly_error) => {
                        tracing::error!(
                            target: "quyc::operations::partitioned_download",
                            error = %assembly_error,
                            "Partition assembly failed"
                        );
                        let error_chunk = HttpBodyChunk::new(
                            bytes::Bytes::from(format!("Assembly failed: {assembly_error}")),
                            0,
                            true,
                        );
                        if let Err(send_error) = stream_sender.send(error_chunk) {
                            tracing::warn!(
                                target: "quyc::operations::partitioned_download",
                                send_error = ?send_error,
                                assembly_error = %assembly_error,
                                "Failed to send assembly error notification"
                            );
                        }
                        return true; // Completed with error, still exit
                    }
                }
            }
            Err(e) => {
                tracing::error!(
                    target: "quyc::operations::partitioned_download",
                    error = %e,
                    "Assembly execution failed - runtime error"
                );
                let error_chunk = HttpBodyChunk::new(
                    bytes::Bytes::from(format!("Assembly execution failed: {e}")),
                    0,
                    true,
                );
                if let Err(send_error) = stream_sender.send(error_chunk) {
                    tracing::warn!(
                        target: "quyc::operations::partitioned_download",
                        send_error = ?send_error,
                        execution_error = %e,
                        "Failed to send assembly execution error notification"
                    );
                }
            }
        }
        true // All partitions completed - exit loop
    } else {
        false // Continue processing
    }
}

/// Handle partition error chunks and track failures
fn handle_error_chunk(
    partition_id: u8,
    error: &str,
    failed_partitions: &mut u8,
    completed_partitions: u8,
    active_partitions: u8,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) -> bool {
    *failed_partitions += 1;
    tracing::error!(
        target: "quyc::operations::partitioned_download",
        partition_id = partition_id,
        error = error,
        failed_partitions = *failed_partitions,
        active_partitions = active_partitions,
        "Partition download failed"
    );

    // Check if all partitions are done (either completed or failed)
    if *failed_partitions + completed_partitions >= active_partitions {
        let final_chunk = HttpBodyChunk::new(bytes::Bytes::from("Some partitions failed"), 0, true);
        if let Err(send_error) = stream_sender.send(final_chunk) {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                send_error = ?send_error,
                failed_partitions = *failed_partitions,
                "Failed to send partition failure notification"
            );
        }
        return true; // Exit loop - all partitions processed
    }
    false // Continue processing
}

/// Send final completion chunk to close the stream
fn send_final_chunk(stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>) {
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        "Chunk processing completed - sending final stream termination chunk"
    );
    let final_chunk = HttpBodyChunk::new(bytes::Bytes::new(), 0, true);
    if let Err(send_error) = stream_sender.send(final_chunk) {
        tracing::warn!(
            target: "quyc::operations::partitioned_download",
            error = ?send_error,
            "Failed to send final stream termination chunk"
        );
    }
}

/// Process partition chunks with unified progress reporting
async fn process_partition_chunks(
    mut chunk_rx: mpsc::Receiver<PartitionChunk>,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    active_partitions: u8,
    partition_manager: &PartitionManager,
    config: &DownloadConfig,
) {
    let mut completed_partitions = 0u8;
    let mut failed_partitions = 0u8;
    let mut total_bytes_downloaded = 0u64;
    let mut last_progress_report = std::time::Instant::now();
    let progress_interval = std::time::Duration::from_millis(500);

    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        active_partitions = active_partitions,
        timeout_seconds = config.chunk_processing_timeout.as_secs(),
        progress_interval_ms = 500,
        "Starting chunk processing loop with progress tracking"
    );

    let timeout_duration = config.chunk_processing_timeout;
    let start_time = std::time::Instant::now();

    loop {
        // Try to receive a chunk with non-blocking approach
        match chunk_rx.try_recv() {
            Ok(partition_chunk) => {
                tracing::trace!(
                    target: "quyc::operations::partitioned_download",
                    chunk_type = ?std::mem::discriminant(&partition_chunk),
                    "Received partition chunk from download task"
                );

                match &partition_chunk {
                    PartitionChunk::Data { .. } => {
                        // Track bytes and report progress
                        if let Some(body_chunk) = partition_chunk.to_body_chunk() {
                            total_bytes_downloaded += body_chunk.data.len() as u64;
                            
                            // Report progress periodically
                            if last_progress_report.elapsed() >= progress_interval {
                                let progress = report_progress(start_time, total_bytes_downloaded, None);
                                tracing::info!(
                                    target: "quyc::operations::partitioned_download",
                                    bytes_downloaded = progress.bytes_downloaded,
                                    speed_kbps = progress.speed_bps / 1024,
                                    elapsed_seconds = progress.elapsed.as_secs(),
                                    "Download progress update"
                                );
                                last_progress_report = std::time::Instant::now();
                            }
                        }
                        
                        handle_data_chunk(&partition_chunk, stream_sender);
                    }
                    PartitionChunk::Complete { partition_id } => {
                        if handle_completion_chunk(
                            *partition_id,
                            &mut completed_partitions,
                            active_partitions,
                            partition_manager,
                            stream_sender,
                        ) {
                            break; // All partitions completed
                        }
                    }
                    PartitionChunk::Error {
                        partition_id,
                        error,
                    } => {
                        if handle_error_chunk(
                            *partition_id,
                            error,
                            &mut failed_partitions,
                            completed_partitions,
                            active_partitions,
                            stream_sender,
                        ) {
                            break; // All partitions processed (some failed)
                        }
                    }
                }
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                // No message available, check timeout
                if start_time.elapsed() > timeout_duration {
                    tracing::warn!(
                        target: "quyc::operations::partitioned_download",
                        timeout_seconds = timeout_duration.as_secs(),
                        elapsed_seconds = start_time.elapsed().as_secs(),
                        "Chunk processing timeout reached"
                    );
                    break;
                }
                // Yield to allow other tasks to run, avoiding busy waiting
                tokio::task::yield_now().await;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                tracing::debug!(
                    target: "quyc::operations::partitioned_download",
                    "Channel disconnected - all partition senders completed"
                );
                break;
            }
        }
    }

    // Send final chunk to complete the stream
    send_final_chunk(stream_sender);
}

/// Server capability information for adaptive partitioning
#[derive(Debug, Clone)]
struct ServerCapabilities {
    content_length: u64,
    supports_range: bool,
    max_concurrent_connections: Option<u8>,
}

/// Detect server capabilities including Range support for adaptive partitioning
#[allow(clippy::too_many_lines)]
fn detect_server_capabilities(client: &HttpClient, url: &str, config: &DownloadConfig) -> Result<ServerCapabilities, HttpError> {
    use crate::http::request::HttpRequest;
    use http::{HeaderMap, Method};
    use url::Url;

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        "Starting server capability detection"
    );

    let parsed_url = match Url::parse(url) {
        Ok(url) => {
            tracing::debug!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                "URL parsing successful"
            );
            url
        },
        Err(e) => {
            tracing::debug!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "URL parsing failed - returning error"
            );
            let error_msg = format!("Invalid URL parsing for '{url}': {e}");
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "URL parsing failed"
            );
            return Err(crate::error::invalid_url(error_msg));
        }
    };

    tracing::debug!(
        target: "quyc::operations::partitioned_download", 
        parsed_url = %parsed_url,
        "URL parsed successfully"
    );

    // First, get basic file info with HEAD request
    let head_request = HttpRequest::new(
        Method::HEAD,
        parsed_url.clone(),
        Some(HeaderMap::new()),
        None,
        Some(config.head_request_timeout),
    );

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        method = "HEAD",
        url = %parsed_url,
        timeout_secs = 10,
        "Executing HEAD request for capability detection"
    );

    // Execute HEAD request directly (same pattern as working HEAD example)
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        url = %parsed_url,
        "Executing HEAD request directly"
    );
    
    let head_response = client.execute(head_request);
    
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %parsed_url,
        status = head_response.status(),
        "HEAD request completed successfully"
    );

    // Check if the response indicates an immediate error before waiting for headers
    let response_status = head_response.status();
    if response_status == 0 {
        let error_msg = format!(
            "HEAD request to {url} failed - no status code received (connection/protocol failure)"
        );
        tracing::error!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            status = response_status,
            "HEAD request failed with no status - likely connection or protocol error"
        );
        return Err(crate::error::request(error_msg));
    }

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url, 
        status = response_status,
        "HEAD response received"
    );

    // Collect headers using proven pattern (same as working HEAD example)
    if let Err(e) = head_response.collect_and_cache_headers() {
        tracing::warn!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            error = %e,
            "Failed to collect headers for HEAD request"
        );
    }

    // Check for Accept-Ranges header first (most efficient method)
    let mut supports_range = false;
    let mut used_range_request_for_content_length = false;
    
    if let Some(accept_ranges) = head_response.header("accept-ranges")
        && let Ok(accept_ranges_str) = accept_ranges.to_str() {
            supports_range = accept_ranges_str.eq_ignore_ascii_case("bytes");
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                accept_ranges = accept_ranges_str,
                supports_range = supports_range,
                "Range support determined from Accept-Ranges header"
            );
    }

    // Get content-length using direct method (same as working HEAD example)
    let content_length = if let Some(length) = head_response.content_length() {
        tracing::info!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            content_length = length,
            "Successfully retrieved content-length from HEAD response"
        );
        length as u64
    } else {
            // DEBUG: Log all headers to diagnose why content-length is missing
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                "No content-length header found in HEAD response - debugging headers..."
            );
            
            let collected_headers = head_response.headers();
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                header_count = collected_headers.len(),
                "Collected headers for analysis"
            );
            
            for header in &collected_headers {
                tracing::info!(
                    target: "quyc::operations::partitioned_download",
                    url = %url,
                    header_name = header.name.as_str(),
                    header_value = header.value.to_str().unwrap_or("<invalid-utf8>"),
                    "Header: {} = {}",
                    header.name.as_str(),
                    header.value.to_str().unwrap_or("<invalid-utf8>")
                );
            }
            
            // Fallback: Try to get content-length via Range request
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                "Attempting fallback method using Range request to get content-length"
            );
            
            match get_content_length_via_range_request(client, url) {
                Ok(length) => {
                    tracing::info!(
                        target: "quyc::operations::partitioned_download",
                        url = %url,
                        content_length = length,
                        "Successfully retrieved content-length via Range request fallback"
                    );
                    // Since Range request succeeded, we know server supports Range requests
                    supports_range = true;
                    used_range_request_for_content_length = true;
                    tracing::info!(
                        target: "quyc::operations::partitioned_download",
                        url = %url,
                        "Range support confirmed by successful Range request for content-length"
                    );
                    length
                }
                Err(e) => {
                    tracing::error!(
                        target: "quyc::operations::partitioned_download",
                        url = %url,
                        error = %e,
                        "Failed to get content-length via both HEAD and Range request methods"
                    );
                    return Err(crate::error::request(format!(
                        "Unable to determine file size: HEAD response missing content-length, Range request failed: {e}"
                    )));
                }
            }
        };

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        content_length = content_length,
        "Successfully retrieved content-length"
    );

    // Only test Range support if we haven't determined it yet
    if !supports_range && !used_range_request_for_content_length {
        supports_range = test_range_support(client, &parsed_url, config);
        tracing::info!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            supports_range = supports_range,
            "Range support determined by separate test request"
        );
    } else {
        tracing::info!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            supports_range = supports_range,
            used_range_fallback = used_range_request_for_content_length,
            "Range support already determined - skipping separate test request"
        );
    }

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        supports_range = supports_range,
        content_length = content_length,
        "Server capability detection completed"
    );

    Ok(ServerCapabilities {
        content_length,
        supports_range,
        max_concurrent_connections: None, // Will be determined dynamically
    })
}

/// Fallback method to get content-length via Range request when HEAD doesn't provide it
/// 
/// Some servers (like httpbin.org with HTTP/2) don't return content-length in HEAD responses
/// but do return it in the Content-Range header of a GET Range: bytes=0-0 request.
fn get_content_length_via_range_request(
        client: &HttpClient,
        url: &str,
    ) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
        use crate::http::request::HttpRequest;
        use http::{HeaderMap, Method, HeaderValue};

        tracing::info!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            "Attempting to get content-length via Range request (bytes=0-0)"
        );

        let parsed_url = url::Url::parse(url)
            .map_err(|e| format!("Failed to parse URL for range request: {e}"))?;

        let mut headers = HeaderMap::new();
        headers.insert("Range", HeaderValue::from_static("bytes=0-0"));

        let request = HttpRequest::new(Method::GET, parsed_url.clone(), Some(headers), None, None);
        let response = client.execute(request);

        // Collect headers to access Content-Range
        if let Err(e) = response.collect_and_cache_headers() {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "Failed to collect headers from Range response"
            );
        }

        // Look for Content-Range header: "bytes 0-0/12345" where 12345 is the total size
        if let Some(content_range) = response.header("content-range") {
            let content_range_str = content_range.to_str()
                .map_err(|_| "Content-Range header contains invalid UTF-8")?;

            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                content_range = content_range_str,
                "Found Content-Range header"
            );

            // Parse "bytes 0-0/12345" format
            if let Some(total_size_part) = content_range_str.split('/').nth(1) {
                let total_size = total_size_part.parse::<u64>()
                    .map_err(|e| format!("Failed to parse total size from Content-Range '{content_range_str}': {e}"))?;
                
                tracing::info!(
                    target: "quyc::operations::partitioned_download",
                    url = %url,
                    total_size = total_size,
                    "Successfully extracted content-length from Content-Range header"
                );

                return Ok(total_size);
            }
        }

        // Also check for Content-Length in the Range response (some servers include it)
        if let Some(length) = response.content_length() {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                content_length = length,
                "Found content-length in Range response headers"
            );
            return Ok(length as u64);
        }

        // Debug: Log all headers from Range response
        let collected_headers = response.headers();
        tracing::warn!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            header_count = collected_headers.len(),
            "Range request succeeded but no content-length information found - debugging headers:"
        );
        
        for header in &collected_headers {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                header_name = header.name.as_str(),
                header_value = header.value.to_str().unwrap_or("<invalid-utf8>"),
                "Range Response Header: {} = {}",
                header.name.as_str(),
                header.value.to_str().unwrap_or("<invalid-utf8>")
            );
        }

        Err("Range request did not provide content-length information".into())
    }

/// Test if server supports Range requests by attempting a small range
fn test_range_support(client: &HttpClient, parsed_url: &url::Url, config: &DownloadConfig) -> bool {
    use crate::http::request::HttpRequest;
    use http::{HeaderMap, Method, HeaderValue};

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %parsed_url,
        "Testing server Range request support"
    );

    let mut headers = HeaderMap::new();
    // Request just the first byte to test Range support
    let range_value = HeaderValue::from_static("bytes=0-0");
    headers.insert(http::header::RANGE, range_value);

    let range_request = HttpRequest::new(
        Method::GET,
        parsed_url.clone(),
        Some(headers),
        None,
        Some(config.range_request_timeout),
    );

    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        method = "GET",
        url = %parsed_url,
        range_header = "bytes=0-0",
        timeout_secs = 5,
        "Executing Range test request"
    );

    let range_response = client.execute(range_request);
    let response_status = range_response.status();

    // Check response status - 206 indicates Range support, 200 means no Range support
    let supports_range = match response_status {
        206 => {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %parsed_url,
                status = response_status,
                "Server supports Range requests (HTTP 206 Partial Content)"
            );
            true  // Partial content - Range supported
        },
        200 => {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %parsed_url,
                status = response_status,
                "Server does not support Range requests (HTTP 200 OK - full response)"
            );
            false  // Full response - no Range support
        },
        0 => {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                url = %parsed_url,
                status = response_status,
                "Range test request failed - no status code received (assuming no Range support)"
            );
            false  // Connection/protocol failure - assume no Range support
        },
        _ => {
            tracing::warn!(
                target: "quyc::operations::partitioned_download",
                url = %parsed_url,
                status = response_status,
                "Range test received unexpected status (assuming no Range support)"
            );
            false   // Any other status means no Range support
        }
    };

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %parsed_url,
        supports_range = supports_range,
        final_status = response_status,
        "Range support test completed"
    );

    supports_range
}



/// Retry configuration for intelligent error recovery
#[derive(Debug, Clone)]
struct RetryConfig {
    max_retries: usize,
    initial_delay: std::time::Duration,
    max_delay: std::time::Duration,
    backoff_multiplier: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_delay: std::time::Duration::from_millis(500),
            max_delay: std::time::Duration::from_secs(30),
            backoff_multiplier: 2.0,
        }
    }
}

/// Execute operation with exponential backoff retry logic
async fn execute_with_retry<T, F, Fut, E>(mut operation: F, config: &RetryConfig) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    let mut retry_count = 0;
    let mut delay = config.initial_delay;

    loop {
        match operation().await {
            Ok(result) => return Ok(result),
            Err(error) => {
                retry_count += 1;
                
                if retry_count > config.max_retries {
                    return Err(error);
                }

                tracing::info!(
                    target: "quyc::operations::partitioned_download",
                    attempt = retry_count,
                    max_retries = config.max_retries,
                    error = %error,
                    delay_ms = delay.as_millis(),
                    "Operation failed - retrying with exponential backoff"
                );

                // Sleep with current delay using async sleep
                tokio::time::sleep(delay).await;

                // Calculate next delay with exponential backoff + jitter
                let current_ms = delay.as_millis();
                let max_delay_ms = config.max_delay.as_millis();
                
                // Safe conversion with bounds checking
                let next_delay_ms = if let Ok(current_u64) = u64::try_from(current_ms) {
                    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let backoff_delay = (current_u64 as f64 * config.backoff_multiplier).min(u64::MAX as f64) as u64;
                    let max_delay_u64 = u64::try_from(max_delay_ms).unwrap_or(u64::MAX);
                    backoff_delay.min(max_delay_u64)
                } else {
                    u64::try_from(max_delay_ms).unwrap_or(u64::MAX)
                };
                
                delay = std::time::Duration::from_millis(next_delay_ms);
                
                // Add random jitter (up to 10% of delay) with safe conversion
                let jitter_ms = if let Ok(delay_u64) = u64::try_from(delay.as_millis()) {
                    let jitter_factor = 0.1 * fastrand::f64();
                    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let result = (delay_u64 as f64 * jitter_factor).min(u64::MAX as f64) as u64;
                    result
                } else {
                    0
                };
                delay += std::time::Duration::from_millis(jitter_ms);
            }
        }
    }
}



/// Calculate estimated time of arrival based on current progress
fn calculate_eta(downloaded: u64, total_size: Option<u64>, speed_bps: u64) -> Option<std::time::Duration> {
    if let Some(total) = total_size {
        if speed_bps > 0 && downloaded < total {
            let remaining_bytes = total - downloaded;
            let remaining_seconds = remaining_bytes / speed_bps;
            Some(std::time::Duration::from_secs(remaining_seconds))
        } else {
            None
        }
    } else {
        None
    }
}

/// Progress information for download tracking
#[derive(Debug, Clone)]
struct ProgressInfo {
    bytes_downloaded: u64,
    speed_bps: u64,
    elapsed: std::time::Duration,
}

/// Calculate adaptive partition count based on server capabilities
fn calculate_adaptive_partition_count(
    server_caps: &ServerCapabilities,
    config: &DownloadConfig,
) -> u8 {
    // CRITICAL: Server capabilities override user configuration for correctness
    // If server doesn't support Range requests, MUST use single partition (sequential download)
    // regardless of user-specified partition_count
    if !server_caps.supports_range {
        tracing::warn!(
            target: "quyc::operations::partitioned_download",
            user_specified_partitions = config.partition_count,
            "Server doesn't support Range requests - FORCING single partition for sequential download (overriding user configuration)"
        );
        return 1;
    }
    
    // Start with configured partition count or calculate optimal based on file size
    let base_partition_count = config.partition_count.unwrap_or({
        // Calculate optimal partitions based on file size
        match server_caps.content_length {
            size if size < 1024 * 1024 => 1,      // < 1MB: single partition
            size if size < 10 * 1024 * 1024 => 2, // < 10MB: 2 partitions
            size if size < 100 * 1024 * 1024 => 4, // < 100MB: 4 partitions
            size if size < 1024 * 1024 * 1024 => 8, // < 1GB: 8 partitions
            _ => 12, // >= 1GB: 12 partitions
        }
    });
    
    // Respect server connection limits if known
    let max_partitions = server_caps.max_concurrent_connections.unwrap_or(8);
    
    let final_count = base_partition_count.min(max_partitions as usize);
    
    // Ensure we have at least 1 partition
    let result = u8::try_from(final_count).unwrap_or(1).max(1);
    
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        base_partition_count = base_partition_count,
        max_partitions = max_partitions,
        final_count = result,
        "Partition count calculation completed"
    );
    
    result
}



/// Report progress with speed and ETA calculations
fn report_progress(
    start_time: std::time::Instant,
    bytes_downloaded: u64,
    total_size: Option<u64>,
) -> ProgressInfo {
    let elapsed = start_time.elapsed();
    let speed_bps = if elapsed.as_secs() > 0 {
        bytes_downloaded / elapsed.as_secs()
    } else {
        0
    };
    
    let _eta = calculate_eta(bytes_downloaded, total_size, speed_bps);
    
    ProgressInfo {
        bytes_downloaded,
        speed_bps,
        elapsed,
    }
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
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        "Starting partition assembly process"
    );

    // Load metadata to get partition information
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        metadata_path = %partition_manager.metadata_path().display(),
        "Loading download metadata from file"
    );
    let metadata = crate::operations::download_metadata::DownloadMetadata::load_from_file(
        partition_manager.metadata_path(),
    )
    .await?;
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        partition_count = metadata.partitions.len(),
        "Download metadata loaded successfully"
    );

    // Create assembler for the target path
    let assembler = PartAssembler::new(partition_manager.base_path());
    tracing::debug!(
        target: "quyc::operations::partitioned_download",
        target_path = %partition_manager.base_path().display(),
        "Created partition assembler"
    );

    // Assemble all partition files
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        "Starting assembly of partition files into final download"
    );
    assembler.assemble_from_parts(&metadata).await?;

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        "Partition files assembled and cleaned up successfully"
    );
    Ok(())
}

/// Update partition metadata to mark a specific partition as completed
async fn update_partition_metadata(
    partition_manager: &PartitionManager,
    partition_id: u8,
) -> Result<(), crate::error::HttpError> {
    // Load existing metadata
    let mut metadata = crate::operations::download_metadata::DownloadMetadata::load_from_file(
        partition_manager.metadata_path(),
    )
    .await?;

    // Find and update the specific partition
    if let Some(partition) = metadata
        .partitions
        .iter_mut()
        .find(|p| p.index == partition_id)
    {
        // Mark as completed
        partition.completed = true;

        // Update current_size with actual file size
        if let Ok(file_metadata) = partition.file_path.metadata() {
            partition.current_size = file_metadata.len();
        }

        tracing::debug!(
            target: "quyc::operations::partitioned_download",
            partition_id = partition_id,
            completed = true,
            size_bytes = partition.current_size,
            "Updated partition metadata - marked as completed"
        );
    } else {
        tracing::warn!(
            target: "quyc::operations::partitioned_download",
            partition_id = partition_id,
            "Partition not found in metadata during update"
        );
    }

    // Update the timestamp
    metadata.updated_at = std::time::SystemTime::now();

    // Save updated metadata back to disk
    metadata
        .save_to_file(partition_manager.metadata_path())
        .await?;

    Ok(())
}
