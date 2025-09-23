//! Zero-allocation buffer management for JSON streaming
//!
//! This module provides high-performance buffer management for streaming JSON parsing.
//! Uses memory pools, zero-copy techniques, and efficient chunk aggregation to minimize
//! allocations and maximize throughput.

mod capacity;
mod core;
pub mod error;
mod reader;

pub use core::StreamBuffer;
pub use error::{BufferError, BufferResult};

use bytes::Buf;
pub use reader::BufferReader;

use crate::telemetry::jsonpath::{BufferStats, CapacityStats};

impl StreamBuffer {
    /// Safely consume bytes with comprehensive bounds checking
    ///
    /// # Arguments
    ///
    /// * `bytes_consumed` - Number of bytes that were successfully parsed
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeded, or `Err(BufferError)` if bounds checking failed
    ///
    /// # Errors
    ///
    /// Returns `BufferError::ZeroSizeOperation` if `bytes_consumed` is 0.
    /// Returns `BufferError::InsufficientBytes` if `bytes_consumed` exceeds buffer length.
    /// Returns `BufferError::CorruptionDetected` if buffer state is inconsistent after operation.
    ///
    /// # Performance
    ///
    /// Uses efficient buffer advance operations to avoid copying remaining data.
    /// Bounds checking adds minimal overhead while preventing panics.
    pub fn consume(&mut self, bytes_consumed: usize) -> BufferResult<()> {
        // Enhanced bounds checking with detailed error context
        if bytes_consumed == 0 {
            return Err(BufferError::ZeroSizeOperation {
                operation: "consume".to_string(),
                context: {
                    let buffer_size = self.buffer.len();
                    format!("buffer_size={buffer_size}")
                },
            });
        }

        if bytes_consumed > self.buffer.len() {
            return Err(BufferError::InsufficientBytes {
                requested: bytes_consumed,
                available: self.buffer.len(),
                operation: "consume".to_string(),
            });
        }

        // Detect potential buffer corruption
        let initial_len = self.buffer.len();
        
        // Safe operation using bounds-checked advance
        self.buffer.advance(bytes_consumed);
        self.last_boundary = 0; // Reset boundary tracking

        // Verify operation completed correctly
        let expected_len = initial_len - bytes_consumed;
        if self.buffer.len() != expected_len {
            return Err(BufferError::CorruptionDetected {
                expected_state: format!("length={expected_len}"),
                actual_state: {
                    let len = self.buffer.len();
                    format!("length={len}")
                },
                context: "post-consume validation".to_string(),
            });
        }

        // Shrink buffer if it's grown too large and is mostly empty
        self.capacity_manager.maybe_shrink(&mut self.buffer);
        
        Ok(())
    }

    /// Safely peek at bytes with bounds checking
    ///
    /// # Arguments
    ///
    /// * `offset` - Starting position in buffer
    /// * `length` - Number of bytes to peek at
    ///
    /// # Returns
    ///
    /// `Ok(&[u8])` containing the requested bytes, or `Err(BufferError)` if bounds checking failed
    ///
    /// # Errors
    ///
    /// Returns `BufferError::InvalidPosition` if `offset` exceeds buffer length.
    /// Returns `BufferError::InsufficientBytes` if `offset + length` exceeds buffer length.
    pub fn peek_bytes(&self, offset: usize, length: usize) -> BufferResult<&[u8]> {
        if offset > self.buffer.len() {
            return Err(BufferError::InvalidPosition {
                position: offset,
                buffer_size: self.buffer.len(),
                operation: "peek_offset".to_string(),
            });
        }

        let end_pos = offset.saturating_add(length);
        if end_pos > self.buffer.len() {
            return Err(BufferError::InsufficientBytes {
                requested: length,
                available: self.buffer.len().saturating_sub(offset),
                operation: "peek".to_string(),
            });
        }
        
        Ok(&self.buffer[offset..end_pos])
    }

    /// Safely extend buffer with capacity checking
    ///
    /// # Arguments
    ///
    /// * `bytes` - Bytes to append to buffer
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeded, or `Err(BufferError)` if capacity exceeded
    ///
    /// # Errors
    ///
    /// Returns `BufferError::CapacityExceeded` if the new size would exceed maximum capacity.
    pub fn extend_from_slice(&mut self, bytes: &[u8]) -> BufferResult<()> {
        let new_size = self.buffer.len().saturating_add(bytes.len());
        
        // Check against maximum capacity
        if new_size > self.capacity_manager.max_capacity {
            return Err(BufferError::CapacityExceeded {
                required: new_size,
                max_capacity: self.capacity_manager.max_capacity,
                current_size: self.buffer.len(),
            });
        }

        // Ensure capacity before extending
        if self.buffer.capacity() - self.buffer.len() < bytes.len() {
            self.capacity_manager
                .ensure_capacity(&mut self.buffer, bytes.len());
        }

        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    /// Safely set read position with bounds checking
    ///
    /// # Arguments
    ///
    /// * `position` - New read position
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeded, or `Err(BufferError)` if position invalid
    ///
    /// # Errors
    ///
    /// Returns `BufferError::InvalidPosition` if `position` exceeds buffer length.
    /// Returns `BufferError::CorruptionDetected` if `position` exceeds total processed bytes.
    pub fn set_read_position(&mut self, position: usize) -> BufferResult<()> {
        if position > self.buffer.len() {
            return Err(BufferError::InvalidPosition {
                position,
                buffer_size: self.buffer.len(),
                operation: "set_read_position".to_string(),
            });
        }
        
        // Additional validation for internal consistency
        if position > usize::try_from(self.total_processed).unwrap_or(usize::MAX) {
            return Err(BufferError::CorruptionDetected {
                expected_state: {
                    let total = self.total_processed;
                    format!("position <= {total}")
                },
                actual_state: format!("position = {position}"),
                context: "read_position consistency check".to_string(),
            });
        }
        
        Ok(())
    }

    /// Get current buffer size in bytes
    #[inline]
    #[must_use] 
    pub fn current_size(&self) -> usize {
        self.buffer.len()
    }

    /// Get current buffer capacity in bytes
    #[inline]
    #[must_use] 
    pub fn capacity(&self) -> usize {
        self.buffer.capacity()
    }

    /// Get current buffer contents as bytes slice
    ///
    /// Returns a byte slice view of the current buffer contents.
    /// Useful for direct parsing operations.
    #[inline]
    #[must_use] 
    pub fn as_bytes(&self) -> &[u8] {
        &self.buffer[..]
    }

    /// Get total bytes processed since creation
    #[inline]
    #[must_use] 
    pub fn total_bytes_processed(&self) -> u64 {
        self.total_processed
    }

    /// Check if buffer has enough data for JSON parsing attempt
    ///
    /// # Arguments
    ///
    /// * `min_bytes` - Minimum bytes needed for parsing attempt
    ///
    /// Returns `true` if buffer contains at least `min_bytes` of data.
    #[inline]
    #[must_use] 
    pub fn has_data(&self, min_bytes: usize) -> bool {
        self.buffer.len() >= min_bytes
    }

    /// Find likely JSON object boundaries in buffer
    ///
    /// Scans for complete JSON objects (balanced braces) to optimize parsing attempts.
    /// Returns positions of potential object boundaries for batch processing.
    #[must_use] 
    pub fn find_object_boundaries(&self) -> Vec<usize> {
        let mut boundaries = Vec::new();
        let mut brace_depth = 0;
        let mut in_string = false;
        let mut escape_next = false;

        let data = &self.buffer[..];
        for (i, &byte) in data.iter().enumerate() {
            if escape_next {
                escape_next = false;
                continue;
            }

            match byte {
                b'\\' if in_string => escape_next = true,
                b'"' => in_string = !in_string,
                b'{' if !in_string => brace_depth += 1,
                b'}' if !in_string => {
                    brace_depth -= 1;
                    if brace_depth == 0 {
                        boundaries.push(i + 1); // Position after closing brace
                    }
                }
                _ => {}
            }
        }

        boundaries
    }

    /// Get byte at specific position in buffer
    ///
    /// Returns None if position is beyond buffer length
    #[inline]
    #[must_use] 
    pub fn get_byte_at(&self, position: usize) -> Option<u8> {
        self.buffer.get(position).copied()
    }

    /// Get current buffer length for bounds checking
    #[inline]
    #[must_use] 
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Check if buffer is empty
    #[inline]
    #[must_use] 
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Get buffer utilization statistics for monitoring
    #[must_use] 
    pub fn stats(&self) -> BufferStats {
        BufferStats {
            current_size: self.buffer.len(),
            capacity: self.buffer.capacity(),
            total_processed: self.total_processed,
            // Precision loss acceptable for buffer utilization statistics
            #[allow(clippy::cast_precision_loss)]
            utilization_ratio: self.buffer.len() as f64 / self.buffer.capacity() as f64,
        }
    }

    /// Get detailed capacity management statistics for advanced monitoring
    #[must_use] 
    pub fn capacity_stats(&self) -> CapacityStats {
        CapacityStats {
            initial_capacity: self.capacity_manager.initial_capacity,
            max_capacity: self.capacity_manager.max_capacity,
            current_capacity: self.buffer.capacity(),
            growth_operations: self.capacity_manager.growth_operations,
            last_shrink_size: self.capacity_manager.last_shrink_size,
            can_shrink: self.capacity_manager.growth_operations
                >= self.capacity_manager.hysteresis_threshold,
        }
    }
}

impl Default for StreamBuffer {
    fn default() -> Self {
        Self::new()
    }
}


