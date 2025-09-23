//! Atomic protocol support tracking operations
//!
//! This module provides lock-free atomic operations for tracking protocol
//! support status, success/failure rates, and timing information.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::types::AtomicProtocolSupport;
use super::utils::current_timestamp_nanos;

impl AtomicProtocolSupport {
    /// Mark protocol as supported
    pub fn mark_supported(&self) {
        self.is_supported.store(true, Ordering::Relaxed);
        self.is_known.store(true, Ordering::Relaxed);
        self.success_count.fetch_add(1, Ordering::Relaxed);
        self.last_success
            .store(current_timestamp_nanos(), Ordering::Relaxed);
        self.last_attempt
            .store(current_timestamp_nanos(), Ordering::Relaxed);
    }

    /// Mark protocol as not supported
    pub fn mark_not_supported(&self) {
        self.is_supported.store(false, Ordering::Relaxed);
        self.is_known.store(true, Ordering::Relaxed);
        self.failure_count.fetch_add(1, Ordering::Relaxed);
        self.last_attempt
            .store(current_timestamp_nanos(), Ordering::Relaxed);
    }

    /// Check if protocol is known to be supported
    pub fn is_supported(&self) -> Option<bool> {
        if self.is_known.load(Ordering::Relaxed) {
            Some(self.is_supported.load(Ordering::Relaxed))
        } else {
            None
        }
    }

    /// Get success rate (0.0 to 1.0)
    #[allow(clippy::cast_precision_loss)]
    pub fn success_rate(&self) -> f64 {
        let successes = self.success_count.load(Ordering::Relaxed);
        let failures = self.failure_count.load(Ordering::Relaxed);
        let total = successes + failures;

        if total == 0 {
            0.0
        } else {
            // Use safe precision-aware success rate calculation
            let precision_threshold = if usize::BITS >= 64 {
                1usize << 53 // For 64-bit platforms
            } else {
                usize::MAX / 2 // For 32-bit platforms, use safe threshold
            };

            if successes > precision_threshold || total > precision_threshold {
                // For very large success counts, use high-precision integer calculation
                let success_rate_scaled = (successes as u128 * 1_000_000_000) / (total as u128);
                (success_rate_scaled as f64) / 1_000_000_000.0
            } else {
                // Safe to use f64 for smaller success counts
                (successes as f64) / (total as f64)
            }
        }
    }

    /// Check if enough time has passed since last failure to retry
    #[must_use]
    pub fn can_retry_after_failure(&self, retry_duration: Duration) -> bool {
        let last_attempt = self.last_attempt.load(Ordering::Relaxed);
        let now = current_timestamp_nanos();
        let elapsed_nanos = now.saturating_sub(last_attempt);
        let elapsed_duration = Duration::from_nanos(elapsed_nanos);

        elapsed_duration >= retry_duration
    }
}
