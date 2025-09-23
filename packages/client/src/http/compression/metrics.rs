//! Compression metrics and performance tracking
//!
//! This module provides comprehensive metrics collection for compression operations,
//! including performance timing, compression ratios, and success/failure rates.

use std::sync::atomic::Ordering;
use std::time::Duration;

/// Minimum compression ratio to be considered worthwhile (1.05 = 5% improvement)
pub(super) const MIN_COMPRESSION_RATIO: f64 = 1.05;

/// Maximum safe integer in f64 is 2^53 - avoid precision loss
const MAX_SAFE_F64_INT: u64 = 1u64 << 53;

/// Record a compression attempt for metrics tracking
pub(super) fn record_compression_attempt(
    data: &[u8],
    stats: Option<&crate::client::core::ClientStats>,
) {
    if let Some(stats) = stats {
        stats.compression_attempted.fetch_add(1, Ordering::Relaxed);
        stats
            .bytes_before_compression
            .fetch_add(data.len() as u64, Ordering::Relaxed);
    }
}

/// Record successful compression metrics
pub(super) fn record_compression_success(
    compressed: &[u8],
    compression_time: Duration,
    stats: Option<&crate::client::core::ClientStats>,
) {
    if let Some(stats) = stats {
        stats.compression_applied.fetch_add(1, Ordering::Relaxed);
        stats
            .bytes_after_compression
            .fetch_add(compressed.len() as u64, Ordering::Relaxed);
        let compression_micros = compression_time.as_micros();
        let compression_micros_u64 = if compression_micros > u128::from(u64::MAX) {
            tracing::warn!(
                target: "quyc::compression",
                compression_micros = compression_micros,
                max_u64 = u64::MAX,
                "Compression time exceeds u64 limits, clamping to max"
            );
            u64::MAX
        } else {
            #[allow(clippy::cast_possible_truncation)]
            {
                compression_micros as u64
            }
        };
        stats
            .compression_time_micros
            .fetch_add(compression_micros_u64, Ordering::Relaxed);
    }
}

/// Record a decompression attempt for metrics tracking
pub(super) fn record_decompression_attempt(
    data: &[u8],
    stats: Option<&crate::client::core::ClientStats>,
) {
    if let Some(stats) = stats {
        stats
            .decompression_attempted
            .fetch_add(1, Ordering::Relaxed);
        stats
            .bytes_before_decompression
            .fetch_add(data.len() as u64, Ordering::Relaxed);
    }
}

/// Record successful decompression metrics
pub(super) fn record_decompression_success(
    decompressed: &[u8],
    decompression_time: Duration,
    stats: Option<&crate::client::core::ClientStats>,
) {
    if let Some(stats) = stats {
        stats.decompression_applied.fetch_add(1, Ordering::Relaxed);
        stats
            .bytes_after_decompression
            .fetch_add(decompressed.len() as u64, Ordering::Relaxed);
        let decompression_micros = decompression_time.as_micros();
        let decompression_micros_u64 = if decompression_micros > u128::from(u64::MAX) {
            tracing::warn!(
                target: "quyc::compression",
                decompression_micros = decompression_micros,
                max_u64 = u64::MAX,
                "Decompression time exceeds u64 limits, clamping to max"
            );
            u64::MAX
        } else {
            #[allow(clippy::cast_possible_truncation)]
            {
                decompression_micros as u64
            }
        };
        stats
            .decompression_time_micros
            .fetch_add(decompression_micros_u64, Ordering::Relaxed);
    }
}

/// Calculate compression ratio with precision-safe arithmetic
#[allow(clippy::cast_precision_loss)]
pub(super) fn calculate_compression_ratio(original_size: usize, compressed_size: usize) -> f64 {
    if compressed_size == 0 {
        return f64::INFINITY; // Avoid division by zero, treat as maximum compression
    }
    let max_safe_usize =
        usize::try_from(MAX_SAFE_F64_INT.min(usize::MAX as u64)).unwrap_or(usize::MAX);
    if original_size > max_safe_usize || compressed_size > max_safe_usize {
        // For very large sizes that might lose precision in f64, use integer comparison
        tracing::debug!(
            target: "quyc::compression",
            original_size = original_size,
            compressed_size = compressed_size,
            "Using integer comparison for very large data sizes to avoid precision loss"
        );
        // If original is significantly larger than compressed, consider it worthwhile
        if original_size >= compressed_size + (compressed_size / 20) {
            // At least 5% reduction
            MIN_COMPRESSION_RATIO + 0.1 // Slightly above threshold
        } else {
            MIN_COMPRESSION_RATIO - 0.1 // Slightly below threshold
        }
    } else {
        // Safe to convert to f64 without precision loss for smaller sizes
        (original_size as f64) / (compressed_size as f64)
    }
}

/// Check if compression ratio meets minimum threshold for effectiveness
pub(super) fn is_compression_worthwhile(original_size: usize, compressed_size: usize) -> bool {
    let ratio = calculate_compression_ratio(original_size, compressed_size);
    ratio >= MIN_COMPRESSION_RATIO
}

/// Log compression statistics for debugging and optimization
pub(super) fn log_compression_stats(
    original_size: usize,
    compressed_size: usize,
    compression_time: Duration,
    algorithm: &str,
) {
    let ratio = calculate_compression_ratio(original_size, compressed_size);
    let savings_percent = if original_size > 0 {
        // Precision loss acceptable for compression ratio calculations
        #[allow(clippy::cast_precision_loss)]
        let result = (1.0 - (compressed_size as f64 / original_size as f64)) * 100.0;
        result
    } else {
        0.0
    };

    tracing::debug!(
        target: "quyc::compression",
        algorithm = algorithm,
        original_size = original_size,
        compressed_size = compressed_size,
        compression_ratio = ratio,
        savings_percent = format!("{:.1}%", savings_percent),
        compression_time_ms = compression_time.as_millis(),
        "Compression completed"
    );
}
