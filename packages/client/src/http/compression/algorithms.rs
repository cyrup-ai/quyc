//! Compression algorithm implementations
//!
//! This module provides the core compression and decompression algorithms
//! (Gzip, Deflate, Brotli) with optimized performance and error handling.

use std::io::{Read, Write};

use flate2::{
    Compression as FlateCompression,
    read::{GzDecoder, DeflateDecoder},
    write::{GzEncoder, DeflateEncoder},
};
use brotli::enc::backward_references::BrotliEncoderMode;
use brotli::{CompressorReader as BrotliEncoder, Decompressor as BrotliDecoder};

use crate::http::headers::CompressionAlgorithm;
use crate::error::HttpError;

use super::buffer_pool::BufferGuard;

/// Default compression buffer size (64KB) - optimal for most use cases
const DEFAULT_BUFFER_SIZE: usize = 65536;

/// Maximum bytes to read during decompression to prevent memory exhaustion (64MB)
const READ_LIMIT: usize = 64 * 1024 * 1024;

/// Execute compression using the specified algorithm
pub(super) fn execute_compression(
    data: &[u8], 
    algorithm: CompressionAlgorithm, 
    level: Option<u32>
) -> Result<Vec<u8>, HttpError> {
    let compression_level = FlateCompression::new(level.unwrap_or(6));
    match algorithm {
        CompressionAlgorithm::Gzip => {
            compress_gzip(data, compression_level)
        },
        CompressionAlgorithm::Deflate => {
            compress_deflate(data, compression_level)
        },
        CompressionAlgorithm::Brotli => {
            compress_with_brotli(data, level.unwrap_or(6))
        },
        CompressionAlgorithm::Identity => {
            Ok(data.to_vec())
        }
    }
}

/// Execute decompression using the specified algorithm
pub(super) fn execute_decompression(
    data: &[u8],
    algorithm: CompressionAlgorithm
) -> Result<Vec<u8>, HttpError> {
    match algorithm {
        CompressionAlgorithm::Gzip => decompress_gzip(data),
        CompressionAlgorithm::Deflate => decompress_deflate(data),
        CompressionAlgorithm::Brotli => decompress_with_brotli(data),
        CompressionAlgorithm::Identity => Ok(data.to_vec()),
    }
}

/// Compress data using Gzip
#[inline]
fn compress_gzip(data: &[u8], compression_level: FlateCompression) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() / 4); // Estimate compressed size
    let output_buffer = buffer_guard.as_mut()?;
    
    {
        let mut encoder = GzEncoder::new(&mut *output_buffer, compression_level);
        encoder.write_all(data).map_err(|e| {
            HttpError::new(crate::error::types::Kind::Request)
                .with(format!("Gzip compression write failed: {e}"))
        })?;
        
        encoder.finish().map_err(|e| {
            HttpError::new(crate::error::types::Kind::Request)
                .with(format!("Gzip compression finish failed: {e}"))
        })?;
    }
    
    Ok(output_buffer.clone())
}

/// Compress data using Deflate
#[inline]
fn compress_deflate(data: &[u8], compression_level: FlateCompression) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() / 4); // Estimate compressed size
    let output_buffer = buffer_guard.as_mut()?;
    
    {
        let mut encoder = DeflateEncoder::new(&mut *output_buffer, compression_level);
        encoder.write_all(data).map_err(|e| {
            HttpError::new(crate::error::types::Kind::Request)
                .with(format!("Deflate compression write failed: {e}"))
        })?;
        
        encoder.finish().map_err(|e| {
            HttpError::new(crate::error::types::Kind::Request)
                .with(format!("Deflate compression finish failed: {e}"))
        })?;
    }
    
    Ok(output_buffer.clone())
}

/// Decompress Gzip data
#[inline]
fn decompress_gzip(data: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() * 4); // Estimate decompressed size
    let output_buffer = buffer_guard.as_mut()?;
    
    let mut decoder = GzDecoder::new(std::io::Cursor::new(data));
    let mut total_read = 0;
    
    loop {
        // Ensure we have space to read
        if output_buffer.len() == output_buffer.capacity() {
            if output_buffer.capacity() >= READ_LIMIT {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with("Decompressed data exceeds safety limit"));
            }
            output_buffer.reserve(DEFAULT_BUFFER_SIZE);
        }
        
        let mut temp_buf = [0u8; 8192];
        match decoder.read(&mut temp_buf) {
            Ok(0) => break, // EOF
            Ok(n) => {
                total_read += n;
                if total_read > READ_LIMIT {
                    return Err(HttpError::new(crate::error::types::Kind::Body)
                        .with("Decompressed data exceeds safety limit"));
                }
                output_buffer.extend_from_slice(&temp_buf[..n]);
            },
            Err(e) => {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with(format!("Decompression read failed: {e}")));
            }
        }
    }
    
    Ok(output_buffer.clone())
}

/// Decompress Deflate data
#[inline]
fn decompress_deflate(data: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() * 4); // Estimate decompressed size
    let output_buffer = buffer_guard.as_mut()?;
    
    let mut decoder = DeflateDecoder::new(std::io::Cursor::new(data));
    let mut total_read = 0;
    
    loop {
        // Ensure we have space to read
        if output_buffer.len() == output_buffer.capacity() {
            if output_buffer.capacity() >= READ_LIMIT {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with("Decompressed data exceeds safety limit"));
            }
            output_buffer.reserve(DEFAULT_BUFFER_SIZE);
        }
        
        let mut temp_buf = [0u8; 8192];
        match decoder.read(&mut temp_buf) {
            Ok(0) => break, // EOF
            Ok(n) => {
                total_read += n;
                if total_read > READ_LIMIT {
                    return Err(HttpError::new(crate::error::types::Kind::Body)
                        .with("Decompressed data exceeds safety limit"));
                }
                output_buffer.extend_from_slice(&temp_buf[..n]);
            },
            Err(e) => {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with(format!("Deflate decompression read failed: {e}")));
            }
        }
    }
    
    Ok(output_buffer.clone())
}

/// Internal helper for Brotli compression
#[inline]
fn compress_with_brotli(data: &[u8], level: u32) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() / 4);
    let output_buffer = buffer_guard.as_mut()?;
    
    let cursor = std::io::Cursor::new(data);
    let params = brotli::enc::BrotliEncoderParams {
        quality: i32::try_from(level.min(11)).unwrap_or(6),
        lgwin: 22, // 4MB window
        mode: BrotliEncoderMode::BROTLI_MODE_GENERIC,
        size_hint: data.len(),
        ..Default::default()
    };
    
    let mut encoder = BrotliEncoder::with_params(cursor, DEFAULT_BUFFER_SIZE, &params);
    
    let mut temp_buf = [0u8; 8192];
    loop {
        match encoder.read(&mut temp_buf) {
            Ok(0) => break,
            Ok(n) => output_buffer.extend_from_slice(&temp_buf[..n]),
            Err(e) => {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with(format!("Brotli compression failed: {e}")));
            }
        }
    }
    
    Ok(output_buffer.clone())
}

/// Internal helper for Brotli decompression
#[inline]
fn decompress_with_brotli(data: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut buffer_guard = BufferGuard::new(data.len() * 4);
    let output_buffer = buffer_guard.as_mut()?;
    
    let cursor = std::io::Cursor::new(data);
    let mut decoder = BrotliDecoder::new(cursor, DEFAULT_BUFFER_SIZE);
    
    let mut total_read = 0;
    
    loop {
        if output_buffer.len() == output_buffer.capacity() {
            if output_buffer.capacity() >= READ_LIMIT {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with("Decompressed data exceeds safety limit"));
            }
            output_buffer.reserve(DEFAULT_BUFFER_SIZE);
        }
        
        let current_len = output_buffer.len();
        output_buffer.resize(output_buffer.capacity(), 0);
        
        match decoder.read(&mut output_buffer[current_len..]) {
            Ok(0) => {
                output_buffer.resize(current_len, 0);
                break;
            },
            Ok(n) => {
                total_read += n;
                if total_read > READ_LIMIT {
                    return Err(HttpError::new(crate::error::types::Kind::Body)
                        .with("Decompressed data exceeds safety limit"));
                }
                output_buffer.resize(current_len + n, 0);
            },
            Err(e) => {
                return Err(HttpError::new(crate::error::types::Kind::Body)
                    .with(format!("Brotli decompression failed: {e}")));
            }
        }
    }
    
    Ok(output_buffer.clone())
}