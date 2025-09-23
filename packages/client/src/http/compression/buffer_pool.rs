//! High-performance buffer pool with automatic size management and reuse
//!
//! This module provides thread-local buffer pools for zero-allocation compression
//! operations with adaptive sizing based on usage patterns.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Maximum buffer size to prevent memory exhaustion (16MB)
pub(super) const MAX_BUFFER_SIZE: usize = 16 * 1024 * 1024;

thread_local! {
    /// Thread-local buffer pool for zero-allocation compression operations
    pub(super) static BUFFER_POOL: RefCell<CompressionBufferPool> = RefCell::new(CompressionBufferPool::new());
}

/// High-performance buffer pool with automatic size management and reuse
#[derive(Debug)]
pub(super) struct CompressionBufferPool {
    /// Pool of reusable buffers, sorted by size for efficient allocation
    buffers: VecDeque<Vec<u8>>,
    /// Total bytes allocated across all buffers
    total_allocated: AtomicUsize,
    /// Maximum allowed pool size in bytes
    max_pool_size: usize,
    /// Buffer size usage statistics for adaptive sizing
    size_histogram: [AtomicUsize; 16],
}

impl CompressionBufferPool {
    /// Creates a new buffer pool with optimal defaults
    #[inline]
    pub(super) fn new() -> Self {
        Self {
            buffers: VecDeque::with_capacity(16),
            total_allocated: AtomicUsize::new(0),
            max_pool_size: 4 * 1024 * 1024, // 4MB max pool size
            size_histogram: Default::default(),
        }
    }

    /// Gets a buffer from the pool or allocates a new one
    /// Uses histogram data to predict optimal size
    #[inline]
    pub(super) fn get_buffer(&mut self, min_size: usize) -> Vec<u8> {
        // Fast path: try to reuse existing buffer
        while let Some(mut buffer) = self.buffers.pop_front() {
            if buffer.capacity() >= min_size {
                buffer.clear();
                return buffer;
            }
            // Buffer too small, don't keep it
            self.total_allocated
                .fetch_sub(buffer.capacity(), Ordering::Relaxed);
        }

        // Predict optimal size based on usage patterns
        let optimal_size = self.predict_optimal_size(min_size);
        let buffer = Vec::with_capacity(optimal_size);
        self.total_allocated
            .fetch_add(optimal_size, Ordering::Relaxed);

        // Record size usage for future predictions
        self.record_size_usage(optimal_size);

        buffer
    }

    /// Returns a buffer to the pool for reuse
    #[inline]
    pub(super) fn return_buffer(&mut self, buffer: Vec<u8>) {
        // Only keep buffer if pool isn't too large and buffer is reasonable size
        if self.total_allocated.load(Ordering::Relaxed) < self.max_pool_size
            && buffer.capacity() <= MAX_BUFFER_SIZE
        {
            self.buffers.push_back(buffer);
        } else {
            self.total_allocated
                .fetch_sub(buffer.capacity(), Ordering::Relaxed);
        }
    }

    /// Predicts optimal buffer size based on historical usage
    #[inline]
    fn predict_optimal_size(&self, min_size: usize) -> usize {
        let mut max_count = 0;
        let mut optimal_size = min_size;

        // Find the most commonly used size bucket
        for (i, count) in self.size_histogram.iter().enumerate() {
            let count_val = count.load(Ordering::Relaxed);
            if count_val > max_count {
                max_count = count_val;
                optimal_size = (1 << (i + 12)).max(min_size); // Start from 4KB
            }
        }

        // Ensure size is reasonable
        optimal_size.clamp(min_size, MAX_BUFFER_SIZE)
    }

    /// Records size usage for adaptive buffer sizing
    #[inline]
    fn record_size_usage(&self, size: usize) {
        if size > 0 {
            let bucket = (size.ilog2().saturating_sub(12) as usize).min(15);
            self.size_histogram[bucket].fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// RAII buffer guard that automatically returns buffers to the pool
pub(super) struct BufferGuard {
    buffer: Option<Vec<u8>>,
}

impl BufferGuard {
    /// Creates a new buffer guard with a buffer from the pool
    #[inline]
    pub(super) fn new(min_size: usize) -> Self {
        let buffer = BUFFER_POOL.with(|pool| pool.borrow_mut().get_buffer(min_size));
        Self {
            buffer: Some(buffer),
        }
    }

    /// Gets a mutable reference to the underlying buffer
    #[inline]
    pub(super) fn as_mut(&mut self) -> Result<&mut Vec<u8>, crate::error::HttpError> {
        self.buffer.as_mut().ok_or_else(|| {
            crate::error::HttpError::new(crate::error::types::Kind::Body)
                .with("Buffer pool exhausted")
        })
    }

    /// Gets an immutable reference to the underlying buffer
    #[inline]
    #[allow(dead_code)]
    pub(super) fn as_ref(&self) -> Result<&Vec<u8>, crate::error::HttpError> {
        self.buffer.as_ref().ok_or_else(|| {
            crate::error::HttpError::new(crate::error::types::Kind::Body)
                .with("Buffer pool exhausted")
        })
    }
}

impl Drop for BufferGuard {
    #[inline]
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            BUFFER_POOL.with(|pool| pool.borrow_mut().return_buffer(buffer));
        }
    }
}
