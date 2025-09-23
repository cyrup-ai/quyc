//! Progress tracking for partitioned downloads with speed calculations

use dashmap::DashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Track and report download progress across partitions
pub struct ProgressTracker {
    /// Progress per partition (`partition_id` -> `bytes_downloaded`)
    partition_progress: DashMap<u8, AtomicU64>,
    /// Total bytes downloaded across all partitions
    total_downloaded: AtomicU64,
    /// Start time for speed calculation
    start_time: Instant,
    /// Last update time for speed calculation
    last_update: std::sync::Mutex<Instant>,
    /// Download speed in bytes per second
    current_speed: AtomicU64,
}

impl ProgressTracker {
    /// Create a new progress tracker
    #[must_use]
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            partition_progress: DashMap::new(),
            total_downloaded: AtomicU64::new(0),
            start_time: now,
            last_update: std::sync::Mutex::new(now),
            current_speed: AtomicU64::new(0),
        }
    }

    /// Update progress for a specific partition
    pub fn update_partition_progress(&self, partition_id: u8, bytes_downloaded: u64) {
        // Update partition-specific progress
        let old_value = self
            .partition_progress
            .entry(partition_id)
            .or_insert_with(|| AtomicU64::new(0))
            .swap(bytes_downloaded, Ordering::Relaxed);

        // Update total progress (add difference)
        let difference = bytes_downloaded.saturating_sub(old_value);
        let new_total = self
            .total_downloaded
            .fetch_add(difference, Ordering::Relaxed)
            + difference;

        // Update download speed
        self.update_speed(new_total);
    }

    /// Calculate total progress percentage
    pub fn progress_percentage(&self, total_size: Option<u64>) -> Option<f64> {
        total_size.map(|total| {
            if total == 0 {
                100.0
            } else {
                // Precision loss is acceptable for percentage calculations
                #[allow(clippy::cast_precision_loss)]
                let downloaded = self.total_downloaded.load(Ordering::Relaxed) as f64;
                #[allow(clippy::cast_precision_loss)]
                let total = total as f64;
                (downloaded / total) * 100.0
            }
        })
    }

    /// Get total bytes downloaded
    pub fn total_downloaded(&self) -> u64 {
        self.total_downloaded.load(Ordering::Relaxed)
    }

    /// Get download speed in bytes per second
    pub fn current_speed(&self) -> u64 {
        self.current_speed.load(Ordering::Relaxed)
    }

    /// Get progress for a specific partition
    pub fn partition_progress(&self, partition_id: u8) -> u64 {
        self.partition_progress
            .get(&partition_id)
            .map_or(0, |entry| entry.load(Ordering::Relaxed))
    }

    /// Get progress for all partitions
    pub fn all_partition_progress(&self) -> Vec<(u8, u64)> {
        self.partition_progress
            .iter()
            .map(|entry| (*entry.key(), entry.value().load(Ordering::Relaxed)))
            .collect()
    }

    /// Calculate elapsed time since start
    pub fn elapsed_time(&self) -> Duration {
        self.start_time.elapsed()
    }

    /// Calculate ETA (estimated time of arrival) if total size is known
    pub fn eta(&self, total_size: Option<u64>) -> Option<Duration> {
        if let Some(total) = total_size {
            let downloaded = self.total_downloaded.load(Ordering::Relaxed);
            let speed = self.current_speed.load(Ordering::Relaxed);

            if speed > 0 && downloaded < total {
                let remaining_bytes = total - downloaded;
                let remaining_seconds = remaining_bytes / speed;
                Some(Duration::from_secs(remaining_seconds))
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Update download speed calculation
    fn update_speed(&self, total_downloaded: u64) {
        let now = Instant::now();
        if let Ok(mut last_update) = self.last_update.lock() {
            let time_diff = now.duration_since(*last_update);

            // Only update speed if enough time has passed (avoid division by zero)
            if time_diff.as_millis() > 100 {
                let elapsed = self.start_time.elapsed();
                if elapsed.as_secs() > 0 {
                    let speed = total_downloaded / elapsed.as_secs();
                    self.current_speed.store(speed, Ordering::Relaxed);
                }
                *last_update = now;
            }
        }
    }

    /// Get a progress report as a formatted string
    pub fn progress_report(&self, total_size: Option<u64>) -> String {
        let downloaded = self.total_downloaded.load(Ordering::Relaxed);
        let speed = self.current_speed.load(Ordering::Relaxed);
        let elapsed = self.elapsed_time();

        if let Some(total) = total_size {
            // Precision loss is acceptable for percentage calculations
            #[allow(clippy::cast_precision_loss)]
            let percentage = (downloaded as f64 / total as f64) * 100.0;
            format!(
                "Progress: {:.1}% ({}/{} bytes) Speed: {}/s Elapsed: {:?}",
                percentage,
                downloaded,
                total,
                format_bytes(speed),
                elapsed
            )
        } else {
            format!(
                "Progress: {} bytes Speed: {}/s Elapsed: {:?}",
                downloaded,
                format_bytes(speed),
                elapsed
            )
        }
    }

    /// Check if all partitions are complete
    pub fn is_complete(&self, expected_partitions: &[u8], partition_sizes: &[(u8, u64)]) -> bool {
        for &partition_id in expected_partitions {
            let downloaded = self.partition_progress(partition_id);
            let expected = partition_sizes
                .iter()
                .find(|(id, _)| *id == partition_id)
                .map_or(0, |(_, size)| *size);

            if downloaded < expected {
                return false;
            }
        }
        true
    }
}

impl Default for ProgressTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// Format bytes in human-readable format
fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    // Precision loss is acceptable for human-readable formatting
    #[allow(clippy::cast_precision_loss)]
    let mut size = bytes as f64;
    let mut unit_index = 0;

    while size >= 1024.0 && unit_index < UNITS.len() - 1 {
        size /= 1024.0;
        unit_index += 1;
    }

    if unit_index == 0 {
        format!("{} {}", bytes, UNITS[unit_index])
    } else {
        format!("{:.1} {}", size, UNITS[unit_index])
    }
}

/// Progress event for streaming
#[derive(Debug, Clone)]
pub struct ProgressEvent {
    /// Total bytes downloaded
    pub total_downloaded: u64,
    /// Total size if known
    pub total_size: Option<u64>,
    /// Progress percentage if total size is known
    pub percentage: Option<f64>,
    /// Current download speed in bytes per second
    pub speed: u64,
    /// Elapsed time since start
    pub elapsed: Duration,
    /// ETA if calculable
    pub eta: Option<Duration>,
    /// Progress per partition
    pub partition_progress: Vec<(u8, u64)>,
    /// Timestamp
    pub timestamp: Instant,
}

impl ProgressEvent {
    /// Create a new progress event from tracker
    pub fn from_tracker(tracker: &ProgressTracker, total_size: Option<u64>) -> Self {
        let total_downloaded = tracker.total_downloaded();
        let percentage = tracker.progress_percentage(total_size);

        Self {
            total_downloaded,
            total_size,
            percentage,
            speed: tracker.current_speed(),
            elapsed: tracker.elapsed_time(),
            eta: tracker.eta(total_size),
            partition_progress: tracker.all_partition_progress(),
            timestamp: Instant::now(),
        }
    }
}
