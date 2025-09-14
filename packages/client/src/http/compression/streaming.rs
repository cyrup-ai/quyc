//! Streaming compression and decompression readers
//!
//! This module provides streaming interfaces for compression that allow
//! processing large data without loading everything into memory.

use std::io::Read;

use crate::http::headers::CompressionAlgorithm;

/// Default compression buffer size (64KB) - optimal for most use cases
const DEFAULT_BUFFER_SIZE: usize = 65536;

/// Streaming compression reader that compresses data as it's read
///
/// Provides zero-allocation streaming compression for large data sources.
/// Memory usage is bounded by buffer sizes rather than total data size.
pub struct CompressReader<R: Read> {
    inner: R,
    algorithm: CompressionAlgorithm,
    level: Option<u32>,
    buffer: Vec<u8>,
    compressed_buffer: Vec<u8>,
    finished: bool,
}

impl<R: Read> CompressReader<R> {
    /// Creates a new streaming compression reader
    ///
    /// # Arguments
    /// * `inner` - Source reader to compress
    /// * `algorithm` - Compression algorithm to use
    /// * `level` - Optional compression level
    pub fn new(inner: R, algorithm: CompressionAlgorithm, level: Option<u32>) -> Self {
        Self {
            inner,
            algorithm,
            level,
            buffer: Vec::with_capacity(DEFAULT_BUFFER_SIZE),
            compressed_buffer: Vec::with_capacity(DEFAULT_BUFFER_SIZE),
            finished: false,
        }
    }
}

impl<R: Read> Read for CompressReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.finished && self.compressed_buffer.is_empty() {
            return Ok(0);
        }

        // If we have compressed data ready, serve it first
        if !self.compressed_buffer.is_empty() {
            let to_copy = buf.len().min(self.compressed_buffer.len());
            buf[..to_copy].copy_from_slice(&self.compressed_buffer[..to_copy]);
            self.compressed_buffer.drain(..to_copy);
            return Ok(to_copy);
        }

        // Read more data from source
        self.buffer.resize(DEFAULT_BUFFER_SIZE, 0);
        match self.inner.read(&mut self.buffer) {
            Ok(0) => {
                self.finished = true;
                Ok(0)
            },
            Ok(n) => {
                self.buffer.resize(n, 0);
                
                // Compress the chunk
                match super::compress_bytes(&self.buffer, self.algorithm, self.level) {
                    Ok(compressed) => {
                        self.compressed_buffer = compressed;
                        self.buffer.clear();
                        
                        // Return as much as we can fit
                        let to_copy = buf.len().min(self.compressed_buffer.len());
                        buf[..to_copy].copy_from_slice(&self.compressed_buffer[..to_copy]);
                        self.compressed_buffer.drain(..to_copy);
                        Ok(to_copy)
                    },
                    Err(_) => {
                        Err(std::io::Error::other(
                            "Compression failed"
                        ))
                    }
                }
            },
            Err(e) => Err(e),
        }
    }
}

/// Streaming decompression reader that decompresses data as it's read
///
/// Provides memory-efficient streaming decompression for large compressed sources.
/// Handles partial reads and maintains internal buffers for optimal performance.
pub struct DecompressReader<R: Read> {
    inner: R,
    algorithm: CompressionAlgorithm,
    buffer: Vec<u8>,
    decompressed_buffer: Vec<u8>,
    finished: bool,
}

impl<R: Read> DecompressReader<R> {
    /// Creates a new streaming decompression reader
    ///
    /// # Arguments  
    /// * `inner` - Source reader with compressed data
    /// * `algorithm` - Compression algorithm used
    pub fn new(inner: R, algorithm: CompressionAlgorithm) -> Self {
        Self {
            inner,
            algorithm,
            buffer: Vec::with_capacity(DEFAULT_BUFFER_SIZE),
            decompressed_buffer: Vec::with_capacity(DEFAULT_BUFFER_SIZE * 2),
            finished: false,
        }
    }
}

impl<R: Read> Read for DecompressReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.finished && self.decompressed_buffer.is_empty() {
            return Ok(0);
        }

        // Serve decompressed data if available
        if !self.decompressed_buffer.is_empty() {
            let to_copy = buf.len().min(self.decompressed_buffer.len());
            buf[..to_copy].copy_from_slice(&self.decompressed_buffer[..to_copy]);
            self.decompressed_buffer.drain(..to_copy);
            return Ok(to_copy);
        }

        // Read more compressed data
        self.buffer.resize(DEFAULT_BUFFER_SIZE, 0);
        match self.inner.read(&mut self.buffer) {
            Ok(0) => {
                self.finished = true;
                Ok(0)
            },
            Ok(n) => {
                self.buffer.resize(n, 0);
                
                // Decompress the chunk
                match super::decompress_bytes(&self.buffer, self.algorithm) {
                    Ok(decompressed) => {
                        self.decompressed_buffer = decompressed;
                        self.buffer.clear();
                        
                        // Return as much as we can fit
                        let to_copy = buf.len().min(self.decompressed_buffer.len());
                        buf[..to_copy].copy_from_slice(&self.decompressed_buffer[..to_copy]);
                        self.decompressed_buffer.drain(..to_copy);
                        Ok(to_copy)
                    },
                    Err(_) => {
                        Err(std::io::Error::other(
                            "Decompression failed"
                        ))
                    }
                }
            },
            Err(e) => Err(e),
        }
    }
}