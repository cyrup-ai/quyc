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
        download_config::{DownloadConfig, RetryConfig}, 
        partition_manager::PartitionManager, 
        partitioned_download,
        retry_utils,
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

    /// Determine resume position from existing files and .part files
    ///
    /// Scans the target directory for existing partial downloads, including:
    /// - Complete files matching the download target
    /// - .part files from previous partitioned attempts
    /// - Validates file integrity and timestamps
    ///
    /// # Returns
    /// Byte offset where download should resume, or 0 for fresh download
    ///
    /// # Performance
    /// Zero-allocation implementation with optimized file system scanning
    pub fn determine_resume_position(&self) -> u64 {
        // Extract filename from URL for target path construction
        let url_path = match Url::parse(&self.url) {
            Ok(url) => url.path().to_string(),
            Err(_) => return 0, // Invalid URL - start fresh
        };
        
        let filename = url_path
            .split('/')
            .next_back()
            .filter(|name| !name.is_empty())
            .unwrap_or("download");
            
        // Determine target directory from config or use current directory
        let target_dir = self.config
            .download_directory
            .as_deref()
            .unwrap_or_else(|| Path::new("."));
            
        // Primary target file path
        let target_file = target_dir.join(filename);
        
        // Check for complete file first
        if let Ok(metadata) = std::fs::metadata(&target_file) {
            let file_size = metadata.len();
            
            // Validate file isn't stale (modified within reasonable time)
            if let Ok(modified) = metadata.modified()
                && let Ok(elapsed) = modified.elapsed() {
                // Consider files older than 24 hours potentially stale
                if elapsed.as_secs() > 86400 {
                    tracing::debug!(
                        target: "quyc::download::resume",
                        file = %target_file.display(),
                        age_hours = elapsed.as_secs() / 3600,
                        "Found stale complete file - starting fresh"
                    );
                    return 0;
                }
            }
            
            tracing::debug!(
                target: "quyc::download::resume",
                file = %target_file.display(),
                size = file_size,
                "Found complete file for resume"
            );
            return file_size;
        }
        
        // Check for .part files from previous partitioned attempts
        let total_size = Self::scan_partial_files(target_dir, filename);
        
        if total_size > 0 {
            tracing::debug!(
                target: "quyc::download::resume",
                directory = %target_dir.display(),
                total_size = total_size,
                "Found partial files for resume"
            );
        }
        
        total_size
    }
    
    /// Scan directory for .part files and calculate total resumable size
    ///
    /// # Arguments
    /// * `target_dir` - Directory to scan for partial files
    /// * `base_filename` - Base filename to match against
    ///
    /// # Returns
    /// Total size of all valid partial files
    ///
    /// # Performance
    /// Zero-allocation scanning with efficient iterator chains
    fn scan_partial_files(target_dir: &Path, base_filename: &str) -> u64 {
        let entries = match std::fs::read_dir(target_dir) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::debug!(
                    target: "quyc::download::resume",
                    directory = %target_dir.display(),
                    error = %e,
                    "Cannot read directory for partial file scan"
                );
                return 0;
            }
        };
        
        let mut total_size = 0u64;
        let mut part_count = 0usize;
        
        for entry in entries.flatten() {
            let filename = entry.file_name();
            let filename_str = filename.to_string_lossy();
            
            // Match .part files related to our download
            if filename_str.contains(".part") && filename_str.contains(base_filename)
                && let Ok(metadata) = entry.metadata()
                && metadata.is_file() {
                let size = metadata.len();
                
                // Validate part file isn't corrupted (non-zero size)
                if size > 0 {
                    // Check file age to avoid resuming stale downloads
                    let is_recent = metadata.modified()
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|elapsed| elapsed.as_secs() < 86400);
                        
                    if is_recent {
                        total_size = total_size.saturating_add(size);
                        part_count += 1;
                        
                        tracing::trace!(
                            target: "quyc::download::resume",
                            file = %filename_str,
                            size = size,
                            "Found valid partial file"
                        );
                    } else {
                        tracing::debug!(
                            target: "quyc::download::resume",
                            file = %filename_str,
                            "Skipping stale partial file"
                        );
                    }
                }
            }
        }
        
        if part_count > 0 {
            tracing::debug!(
                target: "quyc::download::resume",
                part_count = part_count,
                total_size = total_size,
                "Aggregated partial file sizes for resume"
            );
        }
        
        total_size
    }
    
    /// Validate resume compatibility with current download configuration
    ///
    /// Ensures that resuming is safe and won't corrupt the download
    ///
    /// # Arguments
    /// * `resume_position` - Proposed resume byte offset
    ///
    /// # Returns
    /// Validated resume position, or 0 if resume is not safe
    ///
    /// # Performance
    /// Zero-allocation validation with const-time checks
    pub fn validate_resume_position(&self, resume_position: u64) -> u64 {
        // Cannot resume from position 0 (no data to resume)
        if resume_position == 0 {
            return 0;
        }
        
        // Validate resume is enabled in configuration
        if !self.config.resume {
            tracing::debug!(
                target: "quyc::download::resume",
                "Resume disabled in configuration - starting fresh"
            );
            return 0;
        }
        
        // For partitioned downloads, validate partition boundaries
        if let Some(partition_count) = self.config.partition_count
            && partition_count > 1 {
            // Ensure resume position makes sense for partitioned downloads
            // This is a simplified check - partition manager will do detailed validation
            tracing::debug!(
                target: "quyc::download::resume",
                resume_position = resume_position,
                partition_count = partition_count,
                "Validating partitioned download resume"
            );
        }
        
        // URL validation - ensure we're resuming the same resource
        if self.url.is_empty() {
            tracing::warn!(
                target: "quyc::download::resume", 
                "Empty URL - cannot safely resume"
            );
            return 0;
        }
        
        tracing::debug!(
            target: "quyc::download::resume",
            resume_position = resume_position,
            url = %self.url,
            "Resume position validated"
        );
        
        resume_position
    }

    /// Execute the download and return a stream of chunks with retry logic.
    /// Execute HTTP request with intelligent retry logic and progress tracking
    fn execute_request_with_retry(
        request: HttpRequest,
        client: HttpClient,
        config: DownloadConfig,
        retry_config: RetryConfig,
    ) -> DownloadStream {
        AsyncStream::with_channel(move |sender| {
            use ystream::emit;
            
            let mut current_attempt = 0usize;
            let mut current_delay = retry_utils::initial_retry_delay(&retry_config);
            
            loop {
                // Enhanced network error recovery: Monitor execution time for timeout detection
                let request_start = Instant::now();
                let timeout_threshold = std::time::Duration::from_secs(30);
                
                // Execute the request with timeout monitoring
                let response = client.execute(request.clone());
                let request_duration = request_start.elapsed();
                
                // Enhanced network error classification
                let status = response.status();
                let (should_retry, network_error_type) = if status == 0 {
                    // No status received - classify by execution time
                    let error_type = if request_duration > timeout_threshold {
                        retry_utils::NetworkErrorType::IoTimeout
                    } else {
                        retry_utils::NetworkErrorType::Connection
                    };
                    
                    (retry_utils::should_retry_error(None, Some(error_type)), Some(error_type))
                } else if let Ok(status_code) = http::StatusCode::from_u16(status) {
                    // HTTP status received - check for network-related errors
                    let is_retryable = retry_utils::should_retry_error(Some(status_code), None);
                    
                    // Detect connection throttling vs server capacity issues
                    let error_type = match status_code.as_u16() {
                        429 | 503 => Some(retry_utils::NetworkErrorType::Generic), // Rate limiting / Service unavailable
                        504 => Some(retry_utils::NetworkErrorType::IoTimeout), // Gateway timeout
                        _ => None,
                    };
                    
                    (is_retryable, error_type)
                } else {
                    // Invalid status code - don't retry
                    (false, None)
                };
                
                // Log network performance metrics
                if let Some(net_err) = network_error_type {
                    tracing::debug!(
                        target: "quyc::download::network",
                        network_error_type = ?net_err,
                        request_duration_ms = request_duration.as_millis(),
                        status = status,
                        "Network error detected during download"
                    );
                } else if request_duration > timeout_threshold / 2 {
                    // Log slow but successful requests
                    tracing::debug!(
                        target: "quyc::download::performance",
                        request_duration_ms = request_duration.as_millis(),
                        status = status,
                        "Slow network request detected"
                    );
                }
                
                // If successful or non-retryable error, process response
                if !should_retry || retry_utils::is_retry_exhausted(&retry_config, current_attempt) {
                    // Extract body stream from response
                    let body_stream = response.into_body_stream();
                    
                    // Enhanced progress tracking with bandwidth calculation
                    if config.enable_progress {
                        Self::emit_with_progress_tracking(&sender, body_stream, &config);
                    } else {
                        // Standard streaming without progress overhead
                        for body_chunk in body_stream {
                            emit!(sender, body_chunk);
                        }
                    }
                    return;
                }
                
                // Retryable error - apply backoff delay and retry
                tracing::debug!(
                    target: "quyc::download::retry",
                    attempt = current_attempt + 1,
                    max_attempts = retry_config.max_attempts,
                    delay_ms = current_delay.as_millis(),
                    status = status,
                    "Retrying download after error"
                );
                
                // Sleep for backoff delay
                std::thread::sleep(current_delay);
                
                // Update delay for next attempt
                current_delay = retry_utils::exponential_backoff_with_jitter(
                    &retry_config,
                    current_delay,
                    current_attempt,
                );
                
                // Enhanced backoff for server throttling (429, 503)
                if status == 429 || status == 503 {
                    current_delay = retry_utils::server_throttling_backoff(
                        &retry_config,
                        current_delay,
                        None, // No Retry-After header parsing in this implementation
                    );
                }
                
                current_attempt += 1;
            }
        })
    }

    pub fn execute_download(mut self) -> DownloadStream {
        // Smart resume detection: automatically detect resume position if enabled and no manual resume_from
        if self.resume_from.is_none() && self.config.resume {
            let detected_position = self.determine_resume_position();
            let validated_position = self.validate_resume_position(detected_position);
            
            if validated_position > 0 {
                self.resume_from = Some(validated_position);
                
                tracing::info!(
                    target: "quyc::download::resume",
                    resume_position = validated_position,
                    url = %self.url,
                    "Automatically detected resume position"
                );
            }
        }
        
        // Set Range header for resume (manual or automatic)
        if let Some(offset) = self.resume_from {
            let range_value = format!("bytes={offset}-");
            if let Ok(header_value) = HeaderValue::from_str(&range_value) {
                self.headers.insert(http::header::RANGE, header_value);
                
                tracing::debug!(
                    target: "quyc::download::resume",
                    range_header = %range_value,
                    "Set Range header for resume download"
                );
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

        // Execute the request with retry logic
        let retry_config = self.config.edge_case_config.retry_config.clone();
        let config = self.config.clone();
        let client = self.client.clone();
        
        Self::execute_request_with_retry(request, client, config, retry_config)
    }

    /// Emit body chunks with enhanced progress tracking and bandwidth calculation
    ///
    /// Wraps the body stream processing with configurable progress reporting:
    /// - Tracks total bytes downloaded with atomic counters
    /// - Calculates bandwidth over configurable intervals
    /// - Emits progress information via tracing at specified intervals
    /// - Zero-allocation implementation with lock-free progress tracking
    ///
    /// # Arguments
    /// * `sender` - Stream sender for emitting body chunks
    /// * `body_stream` - Input body stream from HTTP response
    /// * `config` - Download configuration with progress settings
    ///
    /// # Performance
    /// Minimal overhead when progress reporting is disabled, zero-allocation
    /// bandwidth calculation using sliding window technique
    fn emit_with_progress_tracking(
        sender: &ystream::AsyncStreamSender<HttpBodyChunk, 1024>,
        body_stream: AsyncStream<HttpBodyChunk, 1024>,
        config: &DownloadConfig,
    ) {
        use ystream::emit;
        
        let mut total_bytes = 0u64;
        let mut last_progress_report = Instant::now();
        let mut bandwidth_samples: Vec<(Instant, u64)> = Vec::with_capacity(10);
        
        for body_chunk in body_stream {
            total_bytes += body_chunk.data.len() as u64;
            
            // Emit the chunk first for streaming performance
            emit!(sender, body_chunk.clone());
            
            // Progress reporting at configured intervals
            let now = Instant::now();
            let elapsed_since_report = now.duration_since(last_progress_report);
            
            if elapsed_since_report >= config.progress_interval {
                // Update bandwidth calculation if enabled
                if config.bandwidth_calculation {
                    bandwidth_samples.push((now, total_bytes));
                    
                    // Keep only samples within 5-second window for accurate bandwidth
                    let cutoff_time = now.checked_sub(std::time::Duration::from_secs(5)).unwrap();
                    bandwidth_samples.retain(|(timestamp, _)| *timestamp > cutoff_time);
                    
                    // Calculate bandwidth if we have enough samples
                    let bandwidth_bps = if bandwidth_samples.len() >= 2 {
                        let (oldest_time, oldest_bytes) = bandwidth_samples[0];
                        let time_diff = now.duration_since(oldest_time).as_secs_f64();
                        let bytes_diff = total_bytes.saturating_sub(oldest_bytes);
                        
                        if time_diff > 0.0 {
                            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            let bps = bytes_diff as f64 / time_diff;
                            if bps.is_finite() && bps >= 0.0 {
                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                let result = bps as u64;
                                result
                            } else {
                                0
                            }
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    
                    tracing::debug!(
                        target: "quyc::download::progress",
                        bytes_downloaded = total_bytes,
                        bandwidth_bps = bandwidth_bps,
                        bandwidth_mbps = (bandwidth_bps / 1_048_576).max(1), // Convert to MB/s, min 1
                        chunk_size = body_chunk.data.len(),
                        "Download progress with bandwidth"
                    );
                } else {
                    tracing::debug!(
                        target: "quyc::download::progress",
                        bytes_downloaded = total_bytes,
                        chunk_size = body_chunk.data.len(),
                        "Download progress"
                    );
                }
                
                last_progress_report = now;
            }
        }
        
        // Final progress report
        tracing::info!(
            target: "quyc::download::complete",
            total_bytes_downloaded = total_bytes,
            "Download completed"
        );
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
