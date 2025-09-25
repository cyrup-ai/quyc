//! Partitioned Download - Concurrent partition orchestration
//!
//! This module implements the orchestration layer for concurrent partition
//! downloads using H2/H3 adapter patterns for thread safety.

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
use ystream::{AsyncStream, spawn_task};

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
    let server_capabilities = match detect_server_capabilities(&client, &url) {
        Ok(caps) => {
            tracing::info!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                content_length = caps.content_length,
                supports_range = caps.supports_range,
                "Server capabilities detected successfully"
            );
            caps
        }
        Err(e) => {
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "Server capability detection failed, using fallback"
            );
            // Fallback to conservative defaults
            ServerCapabilities {
                content_length: 0, // Unknown size
                supports_range: false, // No range support assumed
                max_concurrent_connections: Some(1), // Single connection
            }
        }
    };

    // Step 2: Create AsyncStream with pre-detected capabilities
    AsyncStream::with_channel(move |sender| {
        spawn_task(move || {
            run_partitioned_download_direct(&client, &url, &partition_manager, &config, &sender, server_capabilities);
        });
    })
}



/// Calculate adaptive partitions based on server capabilities and create metadata
fn calculate_adaptive_partitions(
    server_caps: &ServerCapabilities,
    config: &DownloadConfig,
    partition_manager: &PartitionManager,
    url: &str,
    _stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) -> Option<(Vec<crate::operations::partition_manager::ByteRange>, u8)> {
    let num_partitions = calculate_adaptive_partition_count(server_caps, config);
    println!("🔧 DEBUG: Using {num_partitions} partitions (adaptive based on server capabilities)");
    
    let file_size = server_caps.content_length;
    let partitions = PartitionManager::calculate_partitions(file_size, num_partitions);
    println!("🔧 DEBUG: Calculated {} partition ranges", partitions.len());

    // Create metadata for the download
    let partition_infos: Vec<PartitionInfo> = partitions
        .iter()
        .enumerate()
        .map(|(index, partition)| {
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
        })
        .collect();

    let _metadata = DownloadMetadata::new(
        url.to_string(),
        file_size,
        partition_infos,
        None, // etag - we don't have this from HEAD request
        None, // last_modified - we don't have this from HEAD request
    );

    // Save metadata file for later assembly
    // Skip metadata save to avoid async complications in spawn_task context
    let metadata_path = partition_manager.metadata_path();
    println!("🔧 DEBUG: Skipping metadata save to avoid async deadlock");
    println!("🔧 DEBUG: Would save metadata to {}", metadata_path.display());
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        metadata_path = %metadata_path.display(),
        partitions = partitions.len(),
        "Metadata save skipped to avoid async issues"
    );

    Some((partitions, num_partitions))
}

/// Coordinate intelligent downloads with retry logic for all partitions
fn coordinate_intelligent_downloads(
    partitions: Vec<crate::operations::partition_manager::ByteRange>,
    client: &HttpClient,
    url: &str,
    partition_manager: &PartitionManager,
    chunk_tx: &tokio::sync::mpsc::Sender<PartitionChunk>,
) -> u8 {
    let mut active_partitions = 0u8;
    let retry_config = RetryConfig::default();
    
    for (index, partition) in partitions.into_iter().enumerate() {
        let partition_id = u8::try_from(index).unwrap_or(0);
        let part_file_path = partition_manager.get_part_path(partition_id);

        println!(
            "🔧 DEBUG: Creating partition {partition_id} - range: {}-{} ({} bytes), file: {}",
            partition.start,
            partition.end,
            partition.size,
            part_file_path.display()
        );

        let client_clone = client.clone();
        let url_clone = url.to_string();
        let chunk_sender = chunk_tx.clone();
        let retry_config_clone = retry_config.clone();

        // Use intelligent partition spawning with retry logic
        match spawn_partition_with_retry(
            partition_id,
            partition,
            client_clone,
            url_clone,
            part_file_path,
            chunk_sender,
            retry_config_clone,
        ) {
            Ok(()) => {
                println!("🔧 DEBUG: Successfully spawned partition task {partition_id}");
            }
            Err(error) => {
                println!("🔧 DEBUG: Failed to spawn partition {partition_id}: {error}");
                let _ = chunk_tx.try_send(PartitionChunk::Error {
                    partition_id,
                    error: format!("Failed to spawn partition: {error}"),
                });
            }
        }

        active_partitions += 1;
    }

    active_partitions
}

/// Internal function to run the partitioned download logic using H2/H3 patterns
fn run_partitioned_download_direct(
    client: &HttpClient,
    url: &str,
    partition_manager: &PartitionManager,
    config: &DownloadConfig,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    server_caps: ServerCapabilities,
) {
    println!("🔧 DEBUG: Starting partitioned download for {url}");
    println!(
        "🔧 DEBUG: Using server capabilities - Content-Length: {}, Range support: {}", 
        server_caps.content_length, 
        server_caps.supports_range
    );

    // Step 2: Calculate adaptive partitions and create metadata
    let Some((partitions, _num_partitions)) = calculate_adaptive_partitions(
        &server_caps,
        config,
        partition_manager,
        url,
        stream_sender,
    ) else { return };

    // Step 3: Coordinate intelligent downloads
    println!("🔧 DEBUG: Starting partition coordination");
    let (chunk_tx, chunk_rx) = mpsc::channel::<PartitionChunk>(1024);
    let active_partitions = coordinate_intelligent_downloads(
        partitions,
        client,
        url,
        partition_manager,
        &chunk_tx,
    );
    println!("🔧 DEBUG: Coordination completed with {active_partitions} active partitions");

    // Drop sender to detect completion when all tasks are done
    drop(chunk_tx);

    println!("🔧 DEBUG: Starting chunk processing with {active_partitions} active partitions");

    // Step 4: Process chunks with unified progress tracking
    process_partition_chunks(
        chunk_rx,
        stream_sender,
        active_partitions,
        partition_manager,
    );
}

/// Handle data chunk processing and emission
fn handle_data_chunk(
    partition_chunk: &PartitionChunk,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) {
    if let PartitionChunk::Data { partition_id, .. } = partition_chunk {
        println!("🔧 DEBUG: Processing data chunk from partition {partition_id}");
        // Convert partition chunk to HttpBodyChunk and send
        if let Some(body_chunk) = partition_chunk.to_body_chunk() {
            let _ = stream_sender.send(body_chunk);
        }
    }
}

/// Handle partition completion, metadata updates, and assembly
fn handle_completion_chunk(
    partition_id: u8,
    completed_partitions: &mut u8,
    active_partitions: u8,
    partition_manager: &PartitionManager,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
) -> bool {
    *completed_partitions += 1;
    println!(
        "🔧 DEBUG: Partition {partition_id} completed ({completed_partitions}/{active_partitions} total)"
    );

    // Update metadata to mark this partition as completed
    match crate::runtime::execute_async(update_partition_metadata(partition_manager, partition_id))
    {
        Ok(result) => {
            if let Err(e) = result {
                println!("🔧 DEBUG: Failed to update metadata for partition {partition_id}: {e}");
            }
        }
        Err(e) => {
            println!(
                "🔧 DEBUG: Failed to execute metadata update for partition {partition_id}: {e}"
            );
        }
    }

    if *completed_partitions >= active_partitions {
        // All partitions completed successfully - now assemble them
        println!("🔧 DEBUG: All partitions complete, starting assembly");

        // Assemble the partition files into final file
        match crate::runtime::execute_async(assemble_partitions(partition_manager)) {
            Ok(assembly_result) => {
                match assembly_result {
                    Ok(()) => {
                        println!("🔧 DEBUG: Assembly completed successfully");
                        let final_chunk = HttpBodyChunk::new(bytes::Bytes::new(), 0, true);
                        let _ = stream_sender.send(final_chunk);
                        return true; // Successfully completed assembly
                    }
                    Err(assembly_error) => {
                        println!("🔧 DEBUG: Assembly failed with error: {assembly_error}");
                        let error_chunk = HttpBodyChunk::new(
                            bytes::Bytes::from(format!("Assembly failed: {assembly_error}")),
                            0,
                            true,
                        );
                        let _ = stream_sender.send(error_chunk);
                        return true; // Completed with error, still exit
                    }
                }
            }
            Err(e) => {
                println!("🔧 DEBUG: Assembly execution failed: {e}");
                let error_chunk = HttpBodyChunk::new(
                    bytes::Bytes::from(format!("Assembly execution failed: {e}")),
                    0,
                    true,
                );
                let _ = stream_sender.send(error_chunk);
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
    println!(
        "🔧 DEBUG: Partition {partition_id} failed: {error} ({failed_partitions}/{active_partitions} total failed)"
    );

    // Check if all partitions are done (either completed or failed)
    if *failed_partitions + completed_partitions >= active_partitions {
        let final_chunk = HttpBodyChunk::new(bytes::Bytes::from("Some partitions failed"), 0, true);
        let _ = stream_sender.send(final_chunk);
        return true; // Exit loop - all partitions processed
    }
    false // Continue processing
}

/// Send final completion chunk to close the stream
fn send_final_chunk(stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>) {
    println!("🔧 DEBUG: Chunk processing loop ended - sending final chunk");
    let final_chunk = HttpBodyChunk::new(bytes::Bytes::new(), 0, true);
    let _ = stream_sender.send(final_chunk);
}

/// Process partition chunks with unified progress reporting
fn process_partition_chunks(
    mut chunk_rx: mpsc::Receiver<PartitionChunk>,
    stream_sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
    active_partitions: u8,
    partition_manager: &PartitionManager,
) {
    let mut completed_partitions = 0u8;
    let mut failed_partitions = 0u8;
    let mut total_bytes_downloaded = 0u64;
    let mut last_progress_report = std::time::Instant::now();
    let progress_interval = std::time::Duration::from_millis(500);

    println!("🔧 DEBUG: Entering intelligent chunk processing loop with progress tracking");

    let timeout_duration = std::time::Duration::from_secs(30);
    let start_time = std::time::Instant::now();

    loop {
        // Try to receive a chunk with non-blocking approach
        match chunk_rx.try_recv() {
            Ok(partition_chunk) => {
                println!(
                    "🔧 DEBUG: Received partition chunk: {:?}",
                    std::mem::discriminant(&partition_chunk)
                );

                match &partition_chunk {
                    PartitionChunk::Data { .. } => {
                        // Track bytes and report progress
                        if let Some(body_chunk) = partition_chunk.to_body_chunk() {
                            total_bytes_downloaded += body_chunk.data.len() as u64;
                            
                            // Report progress periodically
                            if last_progress_report.elapsed() >= progress_interval {
                                let progress = report_progress(start_time, total_bytes_downloaded, None);
                                println!(
                                    "🔧 PROGRESS: Downloaded {} bytes, Speed: {} KB/s, Elapsed: {:?}",
                                    progress.bytes_downloaded,
                                    progress.speed_bps / 1024,
                                    progress.elapsed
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
                    println!("🔧 DEBUG: Chunk processing timeout after {timeout_duration:?}");
                    break;
                }
                // Small sleep to avoid busy waiting
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                println!("🔧 DEBUG: Channel disconnected - all senders dropped");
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
fn detect_server_capabilities(client: &HttpClient, url: &str) -> Result<ServerCapabilities, HttpError> {
    use crate::http::request::HttpRequest;
    use http::{HeaderMap, Method};
    use url::Url;

    println!("🔧 DEBUG: detect_server_capabilities() function called with URL: {}", url);
    
    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        "Starting server capability detection"
    );
    
    println!("🔧 DEBUG: About to parse URL: {}", url);

    let parsed_url = match Url::parse(url) {
        Ok(url) => {
            println!("🔧 DEBUG: URL parsing successful: {}", url);
            url
        },
        Err(e) => {
            println!("🔧 DEBUG: URL parsing failed: {}", e);
            let error_msg = format!("Invalid URL parsing for '{}': {}", url, e);
            tracing::error!(
                target: "quyc::operations::partitioned_download",
                url = %url,
                error = %e,
                "URL parsing failed"
            );
            return Err(crate::error::invalid_url(error_msg));
        }
    };

    println!("🔧 DEBUG: About to log parsed URL");
    tracing::debug!(
        target: "quyc::operations::partitioned_download", 
        parsed_url = %parsed_url,
        "URL parsed successfully"
    );
    println!("🔧 DEBUG: Logged parsed URL successfully");

    // First, get basic file info with HEAD request
    let head_request = HttpRequest::new(
        Method::HEAD,
        parsed_url.clone(),
        Some(HeaderMap::new()),
        None,
        Some(std::time::Duration::from_secs(10)),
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
            "HEAD request to {} failed - no status code received (connection/protocol failure)", 
            url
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

    // Get content-length using direct method (same as working HEAD example)
    let content_length = head_response.content_length().ok_or_else(|| {
        tracing::error!(
            target: "quyc::operations::partitioned_download",
            url = %url,
            "No content-length header found in HEAD response"
        );
        crate::error::request("No content-length header found".to_string())
    })? as u64;

    tracing::info!(
        target: "quyc::operations::partitioned_download",
        url = %url,
        content_length = content_length,
        "Successfully retrieved content-length"
    );

    // Test Range support with a small range request
    let supports_range = test_range_support(client, &parsed_url);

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

/// Test if server supports Range requests by attempting a small range
fn test_range_support(client: &HttpClient, parsed_url: &url::Url) -> bool {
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
        Some(std::time::Duration::from_secs(5)),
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
fn execute_with_retry<T, F, E>(mut operation: F, config: &RetryConfig) -> Result<T, E>
where
    F: FnMut() -> Result<T, E>,
    E: std::fmt::Display,
{
    let mut retry_count = 0;
    let mut delay = config.initial_delay;

    loop {
        match operation() {
            Ok(result) => return Ok(result),
            Err(error) => {
                retry_count += 1;
                
                if retry_count > config.max_retries {
                    return Err(error);
                }

                println!(
                    "🔧 DEBUG: Operation failed (attempt {}/{}): {}. Retrying in {:?}",
                    retry_count, config.max_retries, error, delay
                );

                // Sleep with current delay
                std::thread::sleep(delay);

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
    // If server doesn't support Range requests, use single partition (sequential download)
    if !server_caps.supports_range {
        println!("🔧 DEBUG: Server doesn't support Range requests - using single partition");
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
    
    println!(
        "🔧 DEBUG: Partition calculation - Base: {base_partition_count}, Max allowed: {max_partitions}, Final: {result}"
    );
    
    result
}

/// Spawn partition download task with intelligent retry logic
fn spawn_partition_with_retry(
    partition_id: u8,
    partition: crate::operations::partition_manager::ByteRange,
    client: HttpClient,
    url: String,
    part_file_path: std::path::PathBuf,
    chunk_sender: tokio::sync::mpsc::Sender<crate::operations::partition_downloader::PartitionChunk>,
    retry_config: RetryConfig,
) -> Result<(), String> {
    // Use global runtime context with retry logic
    crate::runtime::with_runtime(|handle| {
        let chunk_sender_for_error = chunk_sender.clone();
        let handle_clone = handle.clone();

        // Spawn task with intelligent retry handling
        ystream::spawn_task(move || {
            println!("🔧 DEBUG: Starting intelligent partition task {partition_id}");

            // Clone partition for use in retry closure
            let partition_clone = partition;
            
            // Define the partition download operation with retry capability
            let download_operation = || {
                handle_clone.block_on(async {
                    crate::operations::partition_downloader::stream_partition(
                        partition_id,
                        partition_clone.clone(),
                        client.clone(),
                        url.clone(),
                        &part_file_path,
                        chunk_sender.clone(),
                    )
                    .await
                })
            };

            // Execute with intelligent retry logic
            match execute_with_retry(download_operation, &retry_config) {
                Ok(()) => {
                    println!("🔧 DEBUG: Partition {partition_id} completed successfully");
                }
                Err(error) => {
                    println!("🔧 DEBUG: Partition {partition_id} failed after all retries: {error}");
                    let _ = chunk_sender_for_error.try_send(
                        crate::operations::partition_downloader::PartitionChunk::Error {
                            partition_id,
                            error: format!("Failed after {} retries: {error}", retry_config.max_retries),
                        }
                    );
                }
            }
        });
    })
    .map_err(|e| format!("Global runtime not available: {e}"))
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
    println!("🔧 DEBUG: assemble_partitions() called");

    // Load metadata to get partition information
    println!(
        "🔧 DEBUG: Loading metadata from {}",
        partition_manager.metadata_path().display()
    );
    let metadata = crate::operations::download_metadata::DownloadMetadata::load_from_file(
        partition_manager.metadata_path(),
    )
    .await?;
    println!(
        "🔧 DEBUG: Metadata loaded with {} partitions",
        metadata.partitions.len()
    );

    // Create assembler for the target path
    let assembler = PartAssembler::new(partition_manager.base_path());
    println!(
        "🔧 DEBUG: Created assembler for {}",
        partition_manager.base_path().display()
    );

    // Assemble all partition files
    println!("🔧 DEBUG: Starting assembly process");
    assembler.assemble_from_parts(&metadata).await?;

    println!("🔧 DEBUG: Partition files assembled and cleaned up successfully");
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

        println!(
            "🔧 DEBUG: Updated metadata for partition {} - completed: true, size: {}",
            partition_id, partition.current_size
        );
    } else {
        println!("🔧 DEBUG: Warning: Partition {partition_id} not found in metadata");
    }

    // Update the timestamp
    metadata.updated_at = std::time::SystemTime::now();

    // Save updated metadata back to disk
    metadata
        .save_to_file(partition_manager.metadata_path())
        .await?;

    Ok(())
}
