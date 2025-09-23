//! Compression utilities for HTTP/3 request processing
//!
//! This module provides compression algorithm selection and configuration
//! utilities for request and response compression handling.

/// Utility functions for compression handling
pub(super) struct CompressionUtils;

impl CompressionUtils {
    /// Select compression algorithm based on configuration
    pub(super) fn select_compression_algorithm(
        config: &crate::config::HttpConfig,
    ) -> crate::http::headers::CompressionAlgorithm {
        if config.compression.brotli.enabled {
            crate::http::headers::CompressionAlgorithm::Brotli
        } else if config.compression.gzip.enabled {
            crate::http::headers::CompressionAlgorithm::Gzip
        } else if config.compression.deflate.enabled {
            crate::http::headers::CompressionAlgorithm::Deflate
        } else {
            crate::http::headers::CompressionAlgorithm::Identity
        }
    }

    /// Get compression level for the given algorithm
    pub(super) fn get_compression_level(
        algorithm: crate::http::headers::CompressionAlgorithm,
        config: &crate::config::HttpConfig,
    ) -> Option<u32> {
        match algorithm {
            crate::http::headers::CompressionAlgorithm::Brotli => config.compression.brotli.level,
            crate::http::headers::CompressionAlgorithm::Gzip => config.compression.gzip.level,
            crate::http::headers::CompressionAlgorithm::Deflate => config.compression.deflate.level,
            crate::http::headers::CompressionAlgorithm::Identity => None,
        }
    }
}
