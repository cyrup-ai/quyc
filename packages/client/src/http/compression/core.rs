//! Core compression API and content type handling
//!
//! This module provides the main public API for compression operations
//! and content type analysis for determining compression eligibility.

use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::config::HttpConfig;
use crate::error::HttpError;
use crate::http::headers::CompressionAlgorithm;

use super::algorithms::{execute_compression, execute_decompression};
use super::metrics::{
    calculate_compression_ratio, is_compression_worthwhile, log_compression_stats,
    record_compression_attempt, record_compression_success, record_decompression_attempt,
    record_decompression_success,
};

/// Content types that are already compressed and should not be compressed again
/// MUST be sorted alphabetically for `binary_search` to work correctly
static UNCOMPRESSIBLE_TYPES: &[&str] = &[
    // Sorted alphabetically for binary search optimization
    "application/gzip",
    "application/octet-stream",
    "application/pdf",
    "application/x-br",
    "application/x-bzip2",
    "application/x-compress",
    "application/x-deflate",
    "application/x-gzip",
    "application/x-xz",
    "application/zip",
    "audio/mp4",
    "audio/mpeg",
    "audio/ogg",
    "audio/wav",
    "audio/webm",
    "image/avif",
    "image/bmp",
    "image/gif",
    "image/jpeg",
    "image/png",
    "image/webp",
    "video/mp4",
    "video/mpeg",
    "video/quicktime",
    "video/webm",
    "video/x-msvideo",
];

/// Compresses data using the specified algorithm with optimal performance
///
/// # Arguments
/// * `data` - Input data to compress
/// * `algorithm` - Compression algorithm to use
/// * `level` - Optional compression level override
///
/// # Returns
/// * `Ok(Vec<u8>)` - Compressed data
/// * `Err(HttpError)` - Compression failed
///
/// # Errors
///
/// Returns `HttpError` with `Kind::Body` if:
/// - Memory allocation fails during buffer creation or compression operations
/// - Compression engine encounters I/O errors during data processing
/// - Compression finalization fails due to data corruption or resource exhaustion
/// - Unsupported compression level is specified for the algorithm
///
/// # Performance Notes
/// * Uses zero-allocation buffer pool for intermediate operations
/// * Optimized for common compression scenarios
/// * Early return for incompressible data
#[inline]
#[must_use = "Compressed bytes should be used or errors should be handled"]
pub fn compress_bytes(
    data: &[u8],
    algorithm: CompressionAlgorithm,
    level: Option<u32>,
) -> Result<Vec<u8>, HttpError> {
    compress_bytes_with_metrics(data, algorithm, level, None)
}

/// Compress bytes with metrics recording support
///
/// # Errors
///
/// Returns `HttpError` if:
/// - Compression algorithm fails to process input data
/// - Memory allocation fails during compression
/// - Invalid compression level specified
/// - I/O errors during compression operations
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#[must_use = "Compressed bytes should be used or errors should be handled"]
pub fn compress_bytes_with_metrics(
    data: &[u8],
    algorithm: CompressionAlgorithm,
    level: Option<u32>,
    stats: Option<&crate::client::core::ClientStats>,
) -> Result<Vec<u8>, HttpError> {
    // Fast path: empty data
    if data.is_empty() {
        return Ok(Vec::new());
    }

    // Fast path: very small data that won't benefit from compression
    if data.len() < 64 {
        return Ok(data.to_vec());
    }

    let start_time = Instant::now();
    record_compression_attempt(data, stats);

    let result = execute_compression(data, algorithm, level);

    match result {
        Ok(compressed) => {
            let compression_time = start_time.elapsed();

            if is_compression_worthwhile(data.len(), compressed.len()) {
                record_compression_success(&compressed, compression_time, stats);
                log_compression_stats(
                    data.len(),
                    compressed.len(),
                    compression_time,
                    algorithm.encoding_name(),
                );
                Ok(compressed)
            } else {
                // Compression not worthwhile, return original data
                let ratio = calculate_compression_ratio(data.len(), compressed.len());
                tracing::debug!(
                    target: "quyc::compression",
                    algorithm = %algorithm.encoding_name(),
                    ratio = ratio,
                    "Compression ratio insufficient, returning original data"
                );
                Ok(data.to_vec())
            }
        }
        Err(e) => {
            // Record compression error metrics
            if let Some(stats) = stats {
                stats.compression_errors.fetch_add(1, Ordering::Relaxed);
            }

            tracing::error!(
                target: "quyc::compression",
                algorithm = %algorithm.encoding_name(),
                error = %e,
                duration_micros = start_time.elapsed().as_micros(),
                "Compression failed"
            );
            Err(e)
        }
    }
}

/// Decompresses data using the specified algorithm
///
/// # Arguments  
/// * `data` - Compressed input data
/// * `algorithm` - Compression algorithm used
///
/// # Errors
///
/// Returns `HttpError` with `Kind::Body` if:
/// - Input data is corrupted or invalid for the specified algorithm
/// - Decompressed data size would exceed memory safety limits
/// - I/O errors occur during decompression operations
/// - Memory allocation fails during decompression
/// - Unsupported compression format or algorithm variant is encountered
///
/// # Returns
/// * `Ok(Vec<u8>)` - Decompressed data
/// * `Err(HttpError)` - Decompression failed
///
/// # Performance Notes
/// * Uses streaming decompression to handle large data efficiently
/// * Memory-bounded operation with size limits
/// * Optimized for common decompression scenarios
#[inline]
#[must_use = "Decompressed bytes should be used or errors should be handled"]
pub fn decompress_bytes(
    data: &[u8],
    algorithm: CompressionAlgorithm,
) -> Result<Vec<u8>, HttpError> {
    decompress_bytes_with_metrics(data, algorithm, None)
}

/// Decompress bytes with optional metrics recording
///
/// This is the internal implementation that supports metrics tracking
/// for telemetry and monitoring.
///
/// # Errors
///
/// Returns `HttpError` with `Kind::Body` if:
/// - Input data is corrupted or invalid for the specified algorithm
/// - Decompression buffer size exceeds the configured maximum limit
/// - I/O errors occur during decompression operations
/// - Memory allocation fails during decompression
#[inline]
#[must_use = "Decompressed bytes should be used or errors should be handled"]
pub fn decompress_bytes_with_metrics(
    data: &[u8],
    algorithm: CompressionAlgorithm,
    stats: Option<&crate::client::core::ClientStats>,
) -> Result<Vec<u8>, HttpError> {
    // Fast path: empty data
    if data.is_empty() {
        return Ok(Vec::new());
    }

    let start_time = Instant::now();
    record_decompression_attempt(data, stats);

    let result = execute_decompression(data, algorithm);

    match result {
        Ok(decompressed) => {
            let decompression_time = start_time.elapsed();
            record_decompression_success(&decompressed, decompression_time, stats);

            tracing::debug!(
                target: "quyc::compression",
                algorithm = %algorithm.encoding_name(),
                compressed_size = data.len(),
                decompressed_size = decompressed.len(),
                duration_micros = decompression_time.as_micros(),
                "Decompression completed"
            );
            Ok(decompressed)
        }
        Err(e) => {
            // Record decompression error metrics
            if let Some(stats) = stats {
                stats.decompression_errors.fetch_add(1, Ordering::Relaxed);
            }

            tracing::error!(
                target: "quyc::compression",
                algorithm = %algorithm.encoding_name(),
                error = %e,
                duration_micros = start_time.elapsed().as_micros(),
                "Decompression failed"
            );
            Err(e)
        }
    }
}

/// Determines if content should be compressed based on Content-Type and configuration
///
/// Uses fast string matching and lookup tables for optimal performance.
/// Avoids compressing already-compressed formats and binary data.
///
/// # Arguments
/// * `content_type` - Optional Content-Type header value
/// * `config` - HTTP configuration with compression settings
///
/// # Returns
/// * `true` if content should be compressed
/// * `false` if compression should be skipped
#[inline]
#[must_use]
pub fn should_compress_content_type(content_type: Option<&str>, config: &HttpConfig) -> bool {
    // If compression is disabled, never compress
    if !config.compression.request_compression {
        return false;
    }

    let Some(content_type) = content_type else {
        // No content type - compress by default for text-like content
        return true;
    };

    // Fast path: check common compressible types first (branch prediction optimization)
    if content_type.starts_with("text/")
        || content_type.starts_with("application/json")
        || content_type.starts_with("application/javascript")
        || content_type.starts_with("application/xml")
    {
        return true;
    }

    // Skip compression for already-compressed formats
    // Use binary search for efficient lookup (types are sorted)
    UNCOMPRESSIBLE_TYPES.binary_search(&content_type).is_err()
}
