//! Fallback downloader for graceful degradation when partitioning fails
//!
//! Provides single-stream download fallback when partitioning fails,
//! ensuring downloads complete even with incompatible servers.

use crate::{
    client::HttpClient,
    http::{request::HttpRequest, response::HttpBodyChunk},
    operations::download_config::DownloadConfig,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ystream::AsyncStream;

/// Reason for falling back to single-stream download
#[derive(Debug, Clone)]
pub enum FallbackReason {
    /// Server doesn't support Range requests
    RangeNotSupported,
    /// Server doesn't support concurrent connections
    ConcurrentNotSupported,
    /// Partition validation failed
    PartitionValidationFailed {
        failed_partitions: Vec<u8>,
        error: String,
    },
    /// Resume validation failed
    ResumeValidationFailed { reason: String },
    /// Network issues with partitioned download
    NetworkIssues {
        error_count: usize,
        last_error: String,
    },
    /// User requested fallback
    UserRequested,
    /// Integrity check failures
    IntegrityFailures { corrupted_partitions: Vec<u8> },
    /// Performance issues
    PerformanceIssues { reason: String },
}

/// Configuration for fallback downloader
#[derive(Debug, Clone)]
pub struct FallbackConfig {
    /// Maximum retry attempts for network issues
    pub max_retries: usize,
    /// Initial retry delay
    pub initial_retry_delay: Duration,
    /// Maximum retry delay
    pub max_retry_delay: Duration,
    /// Chunk size for reading data
    pub chunk_size: usize,
    /// Whether to enable progress reporting
    pub enable_progress: bool,
    /// Progress report interval
    pub progress_interval: Duration,
    /// Timeout for individual requests
    pub request_timeout: Duration,
    /// Whether to resume existing partial download
    pub resume_partial: bool,
}

impl Default for FallbackConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_retry_delay: Duration::from_millis(500),
            max_retry_delay: Duration::from_secs(30),
            chunk_size: 64 * 1024, // 64KB
            enable_progress: true,
            progress_interval: Duration::from_millis(500),
            request_timeout: Duration::from_secs(60),
            resume_partial: true,
        }
    }
}

/// Fallback downloader for single-stream downloads
pub struct FallbackDownloader {
    client: HttpClient,
    config: FallbackConfig,
    download_config: DownloadConfig,
    fallback_reason: FallbackReason,
}

impl FallbackDownloader {
    /// Create new fallback downloader
    #[must_use]
    pub fn new(
        client: HttpClient,
        download_config: DownloadConfig,
        fallback_reason: FallbackReason,
    ) -> Self {
        Self {
            client,
            config: FallbackConfig::default(),
            download_config,
            fallback_reason,
        }
    }

    /// Create fallback downloader with custom configuration
    #[must_use]
    pub fn with_config(
        client: HttpClient,
        download_config: DownloadConfig,
        fallback_reason: FallbackReason,
        config: FallbackConfig,
    ) -> Self {
        Self {
            client,
            config,
            download_config,
            fallback_reason,
        }
    }

    /// Execute graceful fallback download
    #[must_use]
    pub fn graceful_fallback_download(self) -> AsyncStream<FallbackDownloadChunk, 1024> {
        ystream::AsyncStream::with_channel(move |sender| {
            // Send initial fallback notification
            ystream::emit!(
                sender,
                FallbackDownloadChunk::FallbackStarted {
                    reason: self.fallback_reason.clone(),
                    timestamp: Instant::now(),
                }
            );

            // Determine starting position for resume
            let start_position = if self.config.resume_partial {
                self.determine_resume_position()
            } else {
                0
            };

            // Execute single-stream download with retries
            self.execute_single_stream_download(start_position, &sender);

            // The function handles its own success/error emission
            // No need to emit completion here as it's handled internally
        })
    }

    /// Determine resume position from existing files
    fn determine_resume_position(&self) -> u64 {
        // Check if there's an existing partial download
        let target_path = PathBuf::from(&self.download_config.url); // Simplified path

        // Look for .part files or main file
        if let Ok(metadata) = std::fs::metadata(&target_path) {
            metadata.len()
        } else {
            // Check for .part files from previous partitioned attempts
            if let Ok(entries) =
                std::fs::read_dir(target_path.parent().unwrap_or(&PathBuf::from(".")))
            {
                let mut total_size = 0u64;
                for entry in entries.flatten() {
                    if entry.file_name().to_string_lossy().contains(".part")
                        && let Ok(metadata) = entry.metadata()
                    {
                        total_size += metadata.len();
                    }
                }
                total_size
            } else {
                0
            }
        }
    }

    /// Execute single-stream download with retry logic
    fn execute_single_stream_download(
        &self,
        start_position: u64,
        sender: &ystream::AsyncStreamSender<FallbackDownloadChunk, 1024>,
    ) {
        let current_position = start_position;
        let mut retry_count = 0;
        let mut retry_delay = self.config.initial_retry_delay;

        loop {
            let bytes_downloaded = self.attempt_download(current_position, sender);

            if bytes_downloaded > 0 {
                return; // Download completed successfully
            }
            // Download failed (error was already emitted by attempt_download)
            retry_count += 1;

            if retry_count > self.config.max_retries {
                ystream::emit!(
                    sender,
                    FallbackDownloadChunk::Error {
                        error: format!(
                            "Fallback download failed after {} retries",
                            self.config.max_retries
                        ),
                        is_retryable: false,
                        timestamp: Instant::now(),
                    }
                );
                return;
            }

            // Send retry notification
            ystream::emit!(
                sender,
                FallbackDownloadChunk::RetryAttempt {
                    attempt: retry_count,
                    max_attempts: self.config.max_retries,
                    delay: retry_delay,
                    error: "Download attempt failed".to_string(),
                    timestamp: Instant::now(),
                }
            );

            // Wait before retry
            std::thread::sleep(retry_delay);

            // Exponential backoff with jitter
            retry_delay = (retry_delay * 2).min(self.config.max_retry_delay);
            let jitter = Duration::from_millis(fastrand::u64(0..=100));
            retry_delay += jitter;
        }
    }

    /// Attempt single download from current position
    fn attempt_download(
        &self,
        start_position: u64,
        sender: &ystream::AsyncStreamSender<FallbackDownloadChunk, 1024>,
    ) -> u64 {
        // Parse URL - if parsing fails, emit error and return 0
        let Ok(parsed_url) = url::Url::parse(&self.download_config.url) else {
            if sender
                .try_send(FallbackDownloadChunk::Error {
                    error: format!("Invalid URL: {}", &self.download_config.url),
                    is_retryable: false,
                    timestamp: Instant::now(),
                })
                .is_err()
            {
                // Channel closed
            }
            return 0;
        };

        // Create request with optional Range header for resume
        let mut headers = http::HeaderMap::new();
        if start_position > 0 {
            let Ok(range_value) = http::HeaderValue::from_str(&format!("bytes={start_position}-"))
            else {
                if sender
                    .try_send(FallbackDownloadChunk::Error {
                        error: format!("Invalid range header for position: {start_position}"),
                        is_retryable: false,
                        timestamp: Instant::now(),
                    })
                    .is_err()
                {
                    // Channel closed
                }
                return 0;
            };
            headers.insert(http::header::RANGE, range_value);
        }

        let request = HttpRequest::new(
            http::Method::GET,
            parsed_url,
            Some(headers),
            None,
            Some(self.config.request_timeout),
        );

        // Execute request
        let response = self.client.execute(request);

        // Validate response status
        match response.status() {
            200 => {
                // Full content response
                if start_position > 0 {
                    if sender
                        .try_send(FallbackDownloadChunk::Error {
                            error: "Server doesn't support resume - got 200 instead of 206"
                                .to_string(),
                            is_retryable: false,
                            timestamp: Instant::now(),
                        })
                        .is_err()
                    {
                        // Channel closed
                    }
                    return 0;
                }
            }
            206 => {
                // Partial content response - good for resume
            }
            status => {
                if sender
                    .try_send(FallbackDownloadChunk::Error {
                        error: format!("Unexpected response status: {status}"),
                        is_retryable: false,
                        timestamp: Instant::now(),
                    })
                    .is_err()
                {
                    // Channel closed
                }
                return 0;
            }
        }

        // Get content length if available
        let content_length = response
            .headers()
            .iter()
            .find(|header| header.name.as_str().to_lowercase() == "content-length")
            .and_then(|header| header.value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());

        // Stream download with progress reporting
        let stream = response.into_body_stream();
        let mut total_downloaded = 0u64;
        let mut last_progress = Instant::now();
        let start_time = Instant::now();

        for chunk in stream {
            let chunk_size = chunk.data.len() as u64;
            total_downloaded += chunk_size;

            // Send data chunk
            if sender
                .try_send(FallbackDownloadChunk::Data {
                    data: chunk.data.clone(),
                    offset: start_position + total_downloaded - chunk_size,
                    total_downloaded: start_position + total_downloaded,
                    total_size: content_length.map(|len| start_position + len),
                    timestamp: chunk.timestamp,
                })
                .is_err()
            {
                // Channel closed, stop downloading
                return total_downloaded;
            }

            // Emit progress updates
            if self.config.enable_progress
                && last_progress.elapsed() >= self.config.progress_interval
            {
                let elapsed = start_time.elapsed();
                let speed = if elapsed.as_secs() > 0 {
                    total_downloaded / elapsed.as_secs()
                } else {
                    0
                };

                if sender
                    .try_send(FallbackDownloadChunk::Progress {
                        bytes_downloaded: total_downloaded,
                        total_size: content_length,
                        speed_bps: speed,
                        elapsed,
                        eta: Self::calculate_eta(total_downloaded, content_length, speed),
                        timestamp: Instant::now(),
                    })
                    .is_err()
                {
                    // Channel closed, stop downloading
                    return total_downloaded;
                }

                last_progress = Instant::now();
            }
        }

        // Send completion chunk
        if sender
            .try_send(FallbackDownloadChunk::Complete {
                total_bytes: total_downloaded,
                timestamp: Instant::now(),
            })
            .is_err()
        {
            // Channel closed, but we're done anyway
        }

        total_downloaded
    }

    /// Calculate estimated time of arrival
    fn calculate_eta(downloaded: u64, total_size: Option<u64>, speed_bps: u64) -> Option<Duration> {
        if let Some(total) = total_size {
            if speed_bps > 0 && downloaded < total {
                let remaining_bytes = total - downloaded;
                let remaining_seconds = remaining_bytes / speed_bps;
                Some(Duration::from_secs(remaining_seconds))
            } else {
                None
            }
        } else {
            None
        }
    }
}

/// Chunk types for fallback download stream
#[derive(Debug, Clone)]
pub enum FallbackDownloadChunk {
    /// Fallback download started
    FallbackStarted {
        reason: FallbackReason,
        timestamp: Instant,
    },
    /// Data chunk received
    Data {
        data: bytes::Bytes,
        offset: u64,
        total_downloaded: u64,
        total_size: Option<u64>,
        timestamp: Instant,
    },
    /// Progress update
    Progress {
        bytes_downloaded: u64,
        total_size: Option<u64>,
        speed_bps: u64,
        elapsed: Duration,
        eta: Option<Duration>,
        timestamp: Instant,
    },
    /// Retry attempt notification
    RetryAttempt {
        attempt: usize,
        max_attempts: usize,
        delay: Duration,
        error: String,
        timestamp: Instant,
    },
    /// Download completed successfully
    Complete {
        total_bytes: u64,
        timestamp: Instant,
    },
    /// Error occurred
    Error {
        error: String,
        is_retryable: bool,
        timestamp: Instant,
    },
}

impl Default for FallbackDownloadChunk {
    fn default() -> Self {
        FallbackDownloadChunk::Progress {
            bytes_downloaded: 0,
            total_size: None,
            speed_bps: 0,
            elapsed: Duration::from_secs(0),
            eta: None,
            timestamp: Instant::now(),
        }
    }
}

impl ystream::prelude::MessageChunk for FallbackDownloadChunk {
    fn bad_chunk(error: String) -> Self {
        FallbackDownloadChunk::Error {
            error,
            is_retryable: false,
            timestamp: Instant::now(),
        }
    }

    fn is_error(&self) -> bool {
        matches!(self, FallbackDownloadChunk::Error { .. })
    }

    fn error(&self) -> Option<&str> {
        match self {
            FallbackDownloadChunk::Error { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl FallbackDownloadChunk {
    /// Check if this is a data chunk
    pub fn is_data(&self) -> bool {
        matches!(self, FallbackDownloadChunk::Data { .. })
    }

    /// Get data bytes if this is a data chunk
    pub fn data(&self) -> Option<&bytes::Bytes> {
        match self {
            FallbackDownloadChunk::Data { data, .. } => Some(data),
            _ => None,
        }
    }

    /// Check if download is complete
    pub fn is_complete(&self) -> bool {
        matches!(self, FallbackDownloadChunk::Complete { .. })
    }

    /// Get progress information if available
    pub fn progress_info(&self) -> Option<(u64, Option<u64>, u64)> {
        match self {
            FallbackDownloadChunk::Progress {
                bytes_downloaded,
                total_size,
                speed_bps,
                ..
            } => Some((*bytes_downloaded, *total_size, *speed_bps)),
            FallbackDownloadChunk::Data {
                total_downloaded,
                total_size,
                ..
            } => Some((*total_downloaded, *total_size, 0)),
            _ => None,
        }
    }

    /// Get timestamp
    pub fn timestamp(&self) -> Instant {
        match self {
            FallbackDownloadChunk::FallbackStarted { timestamp, .. }
            | FallbackDownloadChunk::Data { timestamp, .. }
            | FallbackDownloadChunk::Progress { timestamp, .. }
            | FallbackDownloadChunk::RetryAttempt { timestamp, .. }
            | FallbackDownloadChunk::Complete { timestamp, .. }
            | FallbackDownloadChunk::Error { timestamp, .. } => *timestamp,
        }
    }
}

impl FallbackReason {
    /// Get human-readable description of fallback reason
    #[must_use]
    pub fn description(&self) -> String {
        match self {
            FallbackReason::RangeNotSupported => {
                "Server doesn't support Range requests".to_string()
            }
            FallbackReason::ConcurrentNotSupported => {
                "Server doesn't support concurrent connections".to_string()
            }
            FallbackReason::PartitionValidationFailed {
                failed_partitions,
                error,
            } => {
                format!("Partition validation failed for partitions {failed_partitions:?}: {error}")
            }
            FallbackReason::ResumeValidationFailed { reason } => {
                format!("Resume validation failed: {reason}")
            }
            FallbackReason::NetworkIssues {
                error_count,
                last_error,
            } => {
                format!("Network issues ({error_count} errors): {last_error}")
            }
            FallbackReason::UserRequested => "User requested fallback to single-stream".to_string(),
            FallbackReason::IntegrityFailures {
                corrupted_partitions,
            } => {
                format!("Integrity check failed for partitions: {corrupted_partitions:?}")
            }
            FallbackReason::PerformanceIssues { reason } => {
                format!("Performance issues: {reason}")
            }
        }
    }

    /// Check if fallback reason indicates a permanent issue
    #[must_use]
    pub fn is_permanent(&self) -> bool {
        matches!(
            self,
            FallbackReason::RangeNotSupported
                | FallbackReason::ConcurrentNotSupported
                | FallbackReason::UserRequested
        )
    }

    /// Check if fallback reason is due to server incompatibility
    #[must_use]
    pub fn is_server_incompatibility(&self) -> bool {
        matches!(
            self,
            FallbackReason::RangeNotSupported | FallbackReason::ConcurrentNotSupported
        )
    }
}

/// Main function for creating graceful fallback download
#[must_use]
pub fn graceful_fallback_download(
    client: HttpClient,
    download_config: DownloadConfig,
    fallback_reason: FallbackReason,
) -> AsyncStream<FallbackDownloadChunk, 1024> {
    let downloader = FallbackDownloader::new(client, download_config, fallback_reason);
    downloader.graceful_fallback_download()
}

/// Create fallback download with custom configuration
#[must_use]
pub fn graceful_fallback_download_with_config(
    client: HttpClient,
    download_config: DownloadConfig,
    fallback_reason: FallbackReason,
    config: FallbackConfig,
) -> AsyncStream<FallbackDownloadChunk, 1024> {
    let downloader =
        FallbackDownloader::with_config(client, download_config, fallback_reason, config);
    downloader.graceful_fallback_download()
}

/// Convert fallback stream to standard body chunks
#[must_use]
pub fn fallback_to_body_chunks(
    fallback_stream: AsyncStream<FallbackDownloadChunk, 1024>,
) -> AsyncStream<HttpBodyChunk, 1024> {
    ystream::AsyncStream::with_channel(move |sender| {
        for chunk in fallback_stream {
            match chunk {
                FallbackDownloadChunk::Data {
                    data,
                    offset,
                    timestamp,
                    ..
                } => {
                    let body_chunk = HttpBodyChunk {
                        data,
                        offset,
                        is_final: false, // Will be determined by caller
                        timestamp,
                    };
                    ystream::emit!(sender, body_chunk);
                }
                FallbackDownloadChunk::Complete { .. } => {
                    // Emit final chunk
                    let final_chunk = HttpBodyChunk {
                        data: bytes::Bytes::new(),
                        offset: 0,
                        is_final: true,
                        timestamp: Instant::now(),
                    };
                    ystream::emit!(sender, final_chunk);
                    break;
                }
                FallbackDownloadChunk::Error { error, .. } => {
                    let error_chunk = {
                        use ystream::prelude::MessageChunk;
                        HttpBodyChunk::bad_chunk(error)
                    };
                    ystream::emit!(sender, error_chunk);
                    break;
                }
                _ => {
                    // Skip non-data chunks in body stream conversion
                }
            }
        }
    })
}
