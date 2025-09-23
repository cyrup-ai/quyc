//! Zero-allocation HTTP compression and decompression
//!
//! This module provides blazing-fast, memory-efficient compression and decompression
//! capabilities using industry-standard algorithms. All implementations are designed
//! for zero-allocation performance with streaming support for large payloads.
//!
//! # Supported Algorithms
//!
//! - **Gzip**: RFC 1952 compliant gzip compression
//! - **Deflate**: RFC 1951 compliant deflate compression  
//! - **Brotli**: RFC 7932 compliant Brotli compression
//!
//! # Performance Features
//!
//! - Zero-allocation hot paths with buffer pool reuse
//! - Lock-free thread-local buffer management
//! - Streaming processing for memory-bounded operations
//! - Branch prediction optimization for common cases
//! - SIMD acceleration where available
//!
//! # Example Usage
//!
//! ```rust
//! use quyc_client::http::compression::{compress_bytes, CompressionAlgorithm};
//!
//! let data = b"Hello, world!";
//! let compressed = compress_bytes(data, CompressionAlgorithm::Gzip, None)?;
//! let decompressed = decompress_bytes(&compressed, CompressionAlgorithm::Gzip)?;
//! assert_eq!(data, decompressed.as_slice());
//! ```

mod algorithms;
mod buffer_pool;
mod core;
mod metrics;
mod streaming;

// Re-export public API
pub use core::{
    compress_bytes, compress_bytes_with_metrics, decompress_bytes, decompress_bytes_with_metrics,
    should_compress_content_type,
};

pub use streaming::{CompressReader, DecompressReader};

// Internal module access for testing (will be made public in modules if needed)

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HttpConfig;
    use crate::http::headers::CompressionAlgorithm;

    #[test]
    fn test_compression_round_trip() {
        // Use a larger, more repetitive string that compresses well above MIN_COMPRESSION_RATIO
        let original = b"Hello, world! This is a test of compression and decompression. \
                          This text repeats many times to ensure good compression ratio. \
                          Hello, world! This is a test of compression and decompression. \
                          This text repeats many times to ensure good compression ratio. \
                          Hello, world! This is a test of compression and decompression. \
                          This text repeats many times to ensure good compression ratio. \
                          Hello, world! This is a test of compression and decompression. \
                          This text repeats many times to ensure good compression ratio.";

        // Test each algorithm individually
        let compressed_gzip = compress_bytes(original, CompressionAlgorithm::Gzip, None)
            .expect("Gzip compression should succeed");

        // Handle the case where compression might return original data if ratio is insufficient
        if compressed_gzip.len() < original.len() {
            // Data was actually compressed, test decompression
            let decompressed_gzip = decompress_bytes(&compressed_gzip, CompressionAlgorithm::Gzip)
                .expect("Gzip decompression should succeed");
            assert_eq!(original, decompressed_gzip.as_slice());
        } else {
            // Compression returned original data due to insufficient ratio, which is valid
            assert_eq!(compressed_gzip, original);
        }

        let compressed_deflate = compress_bytes(original, CompressionAlgorithm::Deflate, None)
            .expect("Deflate compression should succeed");

        if compressed_deflate.len() < original.len() {
            let decompressed_deflate =
                decompress_bytes(&compressed_deflate, CompressionAlgorithm::Deflate)
                    .expect("Deflate decompression should succeed");
            assert_eq!(original, decompressed_deflate.as_slice());
        } else {
            assert_eq!(compressed_deflate, original);
        }

        let compressed_brotli = compress_bytes(original, CompressionAlgorithm::Brotli, None)
            .expect("Brotli compression should succeed");

        if compressed_brotli.len() < original.len() {
            let decompressed_brotli =
                decompress_bytes(&compressed_brotli, CompressionAlgorithm::Brotli)
                    .expect("Brotli decompression should succeed");
            assert_eq!(original, decompressed_brotli.as_slice());
        } else {
            assert_eq!(compressed_brotli, original);
        }
    }

    #[test]
    fn test_should_compress_content_type() {
        let mut config = HttpConfig::default();
        config.compression.request_compression = true;

        // Should compress
        assert!(should_compress_content_type(Some("text/plain"), &config));
        assert!(should_compress_content_type(
            Some("application/json"),
            &config
        ));
        assert!(should_compress_content_type(None, &config));

        // Should not compress
        assert!(!should_compress_content_type(Some("image/jpeg"), &config));
        assert!(!should_compress_content_type(Some("video/mp4"), &config));
        assert!(!should_compress_content_type(
            Some("application/zip"),
            &config
        ));
    }
}
