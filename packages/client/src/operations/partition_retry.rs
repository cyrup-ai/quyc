//! Partition Retry Logic - Resilient retry mechanism for partition failures
//!
//! This module implements exponential backoff retry logic for failed partition
//! downloads using H2/H3 adapter patterns for thread safety.

use crate::{
    client::HttpClient,
    operations::{
        partition_downloader::{PartitionChunk, stream_partition},
        partition_manager::ByteRange,
    },
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Maximum number of retry attempts per partition
const MAX_RETRY_ATTEMPTS: u8 = 3;

/// Initial retry delay in milliseconds
const INITIAL_RETRY_DELAY_MS: u64 = 1000;

/// Retry manager for tracking and respawning failed partition downloads
#[derive(Debug)]
pub struct PartitionRetryManager {
    /// Track retry attempts for each partition
    retry_counts: HashMap<u8, u8>,
    /// Track last retry time for exponential backoff
    last_retry_time: HashMap<u8, Instant>,
    /// Track failed partitions that need retry
    failed_partitions: Vec<FailedPartition>,
}

/// Information about a failed partition that needs retry
#[derive(Debug, Clone)]
struct FailedPartition {
    partition_id: u8,
    range: ByteRange,
    part_file_path: PathBuf,
    client: HttpClient,
    url: String,
    chunk_sender: mpsc::Sender<PartitionChunk>,
}

impl PartitionRetryManager {
    /// Create a new retry manager
    #[must_use]
    pub fn new() -> Self {
        Self {
            retry_counts: HashMap::new(),
            last_retry_time: HashMap::new(),
            failed_partitions: Vec::new(),
        }
    }

    /// Register a failed partition for retry
    pub fn register_failure(
        &mut self,
        partition_id: u8,
        range: ByteRange,
        part_file_path: PathBuf,
        client: HttpClient,
        url: String,
        chunk_sender: mpsc::Sender<PartitionChunk>,
    ) -> bool {
        let current_attempts = self.retry_counts.get(&partition_id).copied().unwrap_or(0);

        if current_attempts >= MAX_RETRY_ATTEMPTS {
            // Max retries exceeded, don't retry
            return false;
        }

        // Update retry count
        self.retry_counts.insert(partition_id, current_attempts + 1);

        // Add to failed partitions list
        self.failed_partitions.push(FailedPartition {
            partition_id,
            range,
            part_file_path,
            client,
            url,
            chunk_sender,
        });

        true
    }

    /// Check if any partitions are ready for retry and spawn them
    ///
    /// # Panics
    /// Panics if time calculations overflow when computing retry delays
    pub fn process_retries(&mut self) {
        let now = Instant::now();
        let mut ready_retries = Vec::new();

        // Find partitions ready for retry
        self.failed_partitions.retain(|failed| {
            let attempts = self
                .retry_counts
                .get(&failed.partition_id)
                .copied()
                .unwrap_or(0);
            let delay = calculate_exponential_backoff(attempts);

            let last_retry = self
                .last_retry_time
                .get(&failed.partition_id)
                .copied()
                .unwrap_or_else(|| now.checked_sub(delay).unwrap());

            if now.duration_since(last_retry) >= delay {
                ready_retries.push(failed.clone());
                self.last_retry_time.insert(failed.partition_id, now);
                false // Remove from failed_partitions list
            } else {
                true // Keep in list for future retry
            }
        });

        // Spawn retry tasks for ready partitions
        for retry in ready_retries {
            self.spawn_retry_task(retry);
        }
    }

    /// Spawn a retry task for a failed partition
    fn spawn_retry_task(&self, failed: FailedPartition) {
        let partition_id = failed.partition_id;
        let attempts = self.retry_counts.get(&partition_id).copied().unwrap_or(0);

        // Clone everything needed for the retry task
        let range = failed.range;
        let client = failed.client.clone();
        let url = failed.url.clone();
        let part_file_path = failed.part_file_path.clone();
        let chunk_sender = failed.chunk_sender.clone();
        let chunk_sender_error = chunk_sender.clone();
        let chunk_sender_outer_error = chunk_sender.clone();

        // Use global runtime context for retry
        match crate::runtime::with_runtime(|handle| {
            // Clone handle for task
            let handle_clone = handle.clone();

            // Spawn task with global runtime context
            ystream::spawn_task(move || {
                // Log retry attempt
                eprintln!("Retrying partition {partition_id} (attempt {attempts})");

                // Use the global runtime handle to run async code
                let result = handle_clone.block_on(async move {
                    stream_partition(
                        partition_id,
                        range,
                        client,
                        url,
                        part_file_path,
                        chunk_sender,
                    )
                    .await
                });

                // Handle any errors from the partition retry
                if let Err(error) = result {
                    let _ = chunk_sender_error.try_send(
                        crate::operations::partition_downloader::PartitionChunk::Error {
                            partition_id,
                            error,
                        },
                    );
                }
            });
        }) {
            Ok(()) => {
                // Successfully spawned retry task
            }
            Err(error) => {
                // Global runtime not available - send error
                let _ = chunk_sender_outer_error.try_send(
                    crate::operations::partition_downloader::PartitionChunk::Error {
                        partition_id,
                        error: format!("Global runtime not available for partition retry: {error}"),
                    },
                );
            }
        }
    }

    /// Check if a partition has exceeded max retry attempts
    #[must_use]
    pub fn has_exceeded_max_retries(&self, partition_id: u8) -> bool {
        self.retry_counts.get(&partition_id).copied().unwrap_or(0) >= MAX_RETRY_ATTEMPTS
    }

    /// Get the number of retry attempts for a partition
    #[must_use]
    pub fn get_retry_count(&self, partition_id: u8) -> u8 {
        self.retry_counts.get(&partition_id).copied().unwrap_or(0)
    }

    /// Clear retry state for a partition (called on success)
    pub fn clear_partition_state(&mut self, partition_id: u8) {
        self.retry_counts.remove(&partition_id);
        self.last_retry_time.remove(&partition_id);
        self.failed_partitions
            .retain(|f| f.partition_id != partition_id);
    }

    /// Get count of partitions currently pending retry
    #[must_use]
    pub fn pending_retry_count(&self) -> usize {
        self.failed_partitions.len()
    }
}

/// Calculate exponential backoff delay based on attempt number
///
/// Returns delay in the pattern: 1s, 2s, 4s, 8s, 16s...
fn calculate_exponential_backoff(attempt: u8) -> Duration {
    let delay_ms = INITIAL_RETRY_DELAY_MS * (2_u64.pow(u32::from(attempt.saturating_sub(1))));
    Duration::from_millis(delay_ms.min(30_000)) // Cap at 30 seconds
}

/// Enhanced partition retry coordinator for integration with partitioned downloads
pub struct RetryCoordinator {
    retry_manager: PartitionRetryManager,
    /// Track active partitions to detect completion
    active_partitions: HashMap<u8, bool>,
}

impl RetryCoordinator {
    /// Create a new retry coordinator
    #[must_use]
    pub fn new() -> Self {
        Self {
            retry_manager: PartitionRetryManager::new(),
            active_partitions: HashMap::new(),
        }
    }

    /// Register a partition as active
    pub fn register_active_partition(&mut self, partition_id: u8) {
        self.active_partitions.insert(partition_id, true);
    }

    /// Handle partition failure and potentially retry
    pub fn handle_partition_failure(
        &mut self,
        partition_id: u8,
        range: ByteRange,
        part_file_path: PathBuf,
        client: HttpClient,
        url: String,
        chunk_sender: mpsc::Sender<PartitionChunk>,
    ) -> bool {
        // Try to register for retry
        let will_retry = self.retry_manager.register_failure(
            partition_id,
            range,
            part_file_path,
            client,
            url,
            chunk_sender,
        );

        if !will_retry {
            // Max retries exceeded, mark partition as failed permanently
            self.active_partitions.insert(partition_id, false);
        }

        will_retry
    }

    /// Handle partition completion
    pub fn handle_partition_completion(&mut self, partition_id: u8) {
        self.retry_manager.clear_partition_state(partition_id);
        self.active_partitions.insert(partition_id, false);
    }

    /// Process pending retries
    pub fn process_retries(&mut self) {
        self.retry_manager.process_retries();
    }

    /// Check if all partitions are complete (success or permanent failure)
    #[must_use]
    pub fn all_partitions_complete(&self) -> bool {
        self.active_partitions.values().all(|&active| !active)
    }

    /// Get statistics about retry state
    #[must_use]
    pub fn get_stats(&self) -> RetryStats {
        RetryStats {
            pending_retries: self.retry_manager.pending_retry_count(),
            total_partitions: self.active_partitions.len(),
            completed_partitions: self
                .active_partitions
                .values()
                .filter(|&&active| !active)
                .count(),
        }
    }
}

/// Statistics about retry state
#[derive(Debug, Clone)]
pub struct RetryStats {
    pub pending_retries: usize,
    pub total_partitions: usize,
    pub completed_partitions: usize,
}

impl Default for PartitionRetryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for RetryCoordinator {
    fn default() -> Self {
        Self::new()
    }
}
