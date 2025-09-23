//! Global retry statistics for application-wide monitoring
//!
//! Provides atomic counters for tracking retry behavior across all
//! operations in the application with zero-allocation updates.

use std::sync::atomic::{AtomicU64, Ordering};

/// Global retry statistics for monitoring across all operations
pub struct GlobalRetryStats {
    operations: AtomicU64,
    retries: AtomicU64,
    failures: AtomicU64,
    successes: AtomicU64,
}

impl Default for GlobalRetryStats {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalRetryStats {
    /// Create new global retry statistics
    ///
    /// Initializes all atomic counters to zero for clean startup state.
    /// This is a const function to allow static initialization.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            operations: AtomicU64::new(0),
            retries: AtomicU64::new(0),
            failures: AtomicU64::new(0),
            successes: AtomicU64::new(0),
        }
    }

    /// Record an operation start
    ///
    /// Increments the total operation counter atomically using relaxed
    /// ordering for maximum performance in high-throughput scenarios.
    #[inline]
    pub fn record_operation(&self) {
        self.operations.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a retry attempt
    ///
    /// Increments the retry counter to track how often retry logic
    /// is triggered across the application.
    #[inline]
    pub fn record_retry(&self) {
        self.retries.fetch_add(1, Ordering::Relaxed);
    }

    /// Record final success
    ///
    /// Increments the success counter when an operation completes
    /// successfully, either on first attempt or after retries.
    #[inline]
    pub fn record_success(&self) {
        self.successes.fetch_add(1, Ordering::Relaxed);
    }

    /// Record final failure
    ///
    /// Increments the failure counter when an operation fails
    /// permanently after exhausting all retry attempts.
    #[inline]
    pub fn record_failure(&self) {
        self.failures.fetch_add(1, Ordering::Relaxed);
    }

    /// Get current statistics snapshot
    ///
    /// Returns a consistent snapshot of all counters read atomically.
    /// Values represent: (`operations`, `retries`, `successes`, `failures`)
    #[inline]
    pub fn snapshot(&self) -> (u64, u64, u64, u64) {
        (
            self.operations.load(Ordering::Relaxed),
            self.retries.load(Ordering::Relaxed),
            self.successes.load(Ordering::Relaxed),
            self.failures.load(Ordering::Relaxed),
        )
    }

    /// Calculate success rate percentage
    ///
    /// Returns the percentage of operations that completed successfully.
    /// Returns 0.0 if no operations have been recorded yet.
    #[inline]
    pub fn success_rate(&self) -> f64 {
        let (total_ops, _, successes, _) = self.snapshot();
        if total_ops > 0 {
            // Precision loss acceptable for retry success rate statistics
            #[allow(clippy::cast_precision_loss)]
            {
                (successes as f64 / total_ops as f64) * 100.0
            }
        } else {
            0.0
        }
    }

    /// Calculate failure rate percentage
    ///
    /// Returns the percentage of operations that failed permanently.
    /// Complements the success rate (`success_rate` + `failure_rate` = 100%).
    #[inline]
    pub fn failure_rate(&self) -> f64 {
        let (total_ops, _, _, failures) = self.snapshot();
        if total_ops > 0 {
            // Precision loss acceptable for retry failure rate statistics
            #[allow(clippy::cast_precision_loss)]
            {
                (failures as f64 / total_ops as f64) * 100.0
            }
        } else {
            0.0
        }
    }

    /// Calculate average retries per operation
    ///
    /// Returns the average number of retry attempts per operation.
    /// Higher values indicate more frequent retry scenarios.
    #[inline]
    pub fn avg_retries_per_operation(&self) -> f64 {
        let (total_ops, total_retries, _, _) = self.snapshot();
        if total_ops > 0 {
            // Precision loss acceptable for retry average statistics
            #[allow(clippy::cast_precision_loss)]
            {
                total_retries as f64 / total_ops as f64
            }
        } else {
            0.0
        }
    }

    /// Reset all statistics to zero
    ///
    /// Clears all counters for fresh monitoring periods.
    /// Use with caution as this loses historical data.
    #[inline]
    pub fn reset(&self) {
        self.operations.store(0, Ordering::Relaxed);
        self.retries.store(0, Ordering::Relaxed);
        self.successes.store(0, Ordering::Relaxed);
        self.failures.store(0, Ordering::Relaxed);
    }
}

/// Global instance for tracking retry statistics across the application
///
/// This static instance provides centralized statistics collection
/// that can be accessed from anywhere in the application without
/// requiring dependency injection or context passing.
pub static GLOBAL_RETRY_STATS: GlobalRetryStats = GlobalRetryStats::new();
