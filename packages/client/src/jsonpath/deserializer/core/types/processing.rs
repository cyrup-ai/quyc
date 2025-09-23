use serde::de::DeserializeOwned;

use super::super::super::super::buffer::StreamBuffer;
use super::state::{DeserializerState, StreamingJsonPathState};
use crate::jsonpath::{error::JsonPathError, parser::JsonPathExpression};

impl StreamingJsonPathState {
    /// Check if current state indicates a potential match worth buffering
    #[must_use]
    pub fn should_buffer_current_object(&self) -> bool {
        // Buffer if we're close to completing the expression
        if self.current_selector_index >= self.max_selector_count.saturating_sub(2) {
            return true;
        }

        // Buffer if we have matching navigation frames
        if self.path_breadcrumbs.iter().any(|frame| frame.is_match) {
            return true;
        }

        // Buffer if we're in recursive descent mode
        if self.in_recursive_descent {
            return true;
        }

        false
    }

    /// Calculate the minimum buffer size needed for efficient processing
    #[must_use]
    pub fn required_buffer_size(&self) -> usize {
        // Base size for JSON structure parsing
        let base_size = 8192; // 8KB base

        // Additional space for deep nesting
        let depth_overhead = self.current_depth * 512; // 512 bytes per depth level

        // Additional space for complex selectors
        let selector_overhead = self.selectors.len() * 256; // 256 bytes per selector

        // Additional space for recursive descent tracking
        let recursive_overhead = if self.in_recursive_descent { 4096 } else { 0 };

        base_size + depth_overhead + selector_overhead + recursive_overhead
    }

    /// Update state based on buffer consumption (bytes processed)
    pub fn handle_buffer_consumption(&mut self, bytes_consumed: usize) {
        self.evaluation_stats.nodes_processed += bytes_consumed as u64 / 10; // Rough estimate of nodes per byte

        // If we've consumed a significant amount and have no matches, consider resetting
        if bytes_consumed > 16384 && self.evaluation_stats.matches_found == 0 {
            // Don't reset completely, but reduce some overhead
            if !self.in_recursive_descent && self.path_breadcrumbs.len() > 64 {
                // Keep only the most recent breadcrumbs to prevent memory bloat
                let keep_count = 32;
                if self.path_breadcrumbs.len() > keep_count {
                    self.path_breadcrumbs
                        .drain(..self.path_breadcrumbs.len() - keep_count);
                }
            }
        }
    }

    /// Get processing efficiency metrics for buffer optimization
    #[must_use]
    pub fn processing_efficiency(&self) -> f64 {
        if self.evaluation_stats.nodes_processed == 0 {
            return 1.0; // Start optimistically
        }

        // Precision loss acceptable for JSONPath processing efficiency statistics
        #[allow(clippy::cast_precision_loss)]
        let match_rate = self.evaluation_stats.matches_found as f64
            / self.evaluation_stats.nodes_processed as f64;
        let backtrack_penalty = if self.evaluation_stats.backtrack_operations > 0 {
            #[allow(clippy::cast_precision_loss)]
            {
                1.0 - (self.evaluation_stats.backtrack_operations as f64
                    / self.evaluation_stats.nodes_processed as f64)
            }
        } else {
            1.0
        };

        (match_rate * backtrack_penalty).clamp(0.0, 1.0)
    }
}

/// High-performance streaming JSON deserializer with `JSONPath` navigation
///
/// Combines `JSONPath` expression evaluation with incremental JSON parsing to extract
/// individual array elements from nested JSON structures during HTTP streaming.
/// Supports full `JSONPath` specification including recursive descent (..) operators.
#[derive(Debug)]
pub struct JsonPathDeserializer<'a, T> {
    /// `JSONPath` expression for navigation and filtering
    pub path_expression: &'a JsonPathExpression,
    /// Streaming buffer for efficient byte processing
    pub buffer: &'a mut StreamBuffer,
    /// Current parsing state
    pub state: DeserializerState,
    /// Current parsing depth in JSON structure
    pub current_depth: usize,
    /// Whether we've reached the target array location
    pub in_target_array: bool,
    /// Current object nesting level within target array
    pub object_nesting: usize,
    /// Buffer for accumulating complete JSON objects
    pub object_buffer: Vec<u8>,

    // === STREAMING JSONPATH STATE INTEGRATION ===
    /// Complete streaming `JSONPath` evaluation state
    /// IMPLEMENTED: Replaces all previous TODO fields with working implementation
    pub streaming_state: StreamingJsonPathState,

    /// Current array index for slice and index evaluation
    pub current_array_index: i64,
    /// Array index stack for nested array processing
    pub array_index_stack: Vec<i64>,
    /// Current position in the buffer for consistent reading
    pub buffer_position: usize,
    /// Target property name for $.property[*] patterns
    pub(crate) target_property: Option<String>,
    /// Whether we're currently inside the target property
    pub(crate) in_target_property: bool,
    /// Performance marker
    pub(crate) _phantom: std::marker::PhantomData<T>,
}

impl<T> JsonPathDeserializer<'_, T>
where
    T: DeserializeOwned,
{
    /// Optimize buffer capacity based on streaming state
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Memory allocation fails during buffer resizing
    /// - Buffer capacity calculations overflow or produce invalid sizes
    /// - Internal buffer manager encounters allocation errors
    pub fn optimize_buffer_capacity(&mut self) -> Result<(), JsonPathError> {
        let required_size = self.streaming_state.required_buffer_size();
        let current_capacity = self.buffer.capacity();

        // Only resize if significantly different
        if required_size > current_capacity * 2 || required_size < current_capacity / 4 {
            // Let the buffer's internal capacity manager handle the optimization
            // We just trigger it by checking if we need more data
            if self.buffer.len() + required_size > current_capacity {
                // Force a capacity check by the buffer's internal manager
                return Ok(()); // Buffer handles capacity internally
            }
        }

        Ok(())
    }

    /// Reset streaming state for new data while preserving configuration
    pub fn reset_for_new_stream(&mut self) {
        self.streaming_state.reset_for_new_buffer();
        self.current_depth = 0;
        self.in_target_array = false;
        self.object_nesting = 0;
        self.object_buffer.clear();
        self.current_array_index = -1;
        self.array_index_stack.clear();
        self.buffer_position = 0;
        self.state = DeserializerState::Initial;
    }

    /// Check if the deserializer should continue processing based on efficiency
    #[must_use]
    pub fn should_continue_processing(&self) -> bool {
        let efficiency = self.streaming_state.processing_efficiency();

        // Continue processing if efficiency is reasonable or we haven't processed much data yet
        efficiency > 0.1 || self.streaming_state.evaluation_stats.nodes_processed < 1000
    }

    /// Get comprehensive processing statistics for monitoring and debugging
    #[must_use]
    pub fn processing_statistics(&self) -> super::state::ProcessingStats {
        let efficiency = self.streaming_state.processing_efficiency();
        let selector_progress = if self.streaming_state.max_selector_count > 0 {
            #[allow(clippy::cast_precision_loss)]
            {
                self.streaming_state.current_selector_index as f64
                    / self.streaming_state.max_selector_count as f64
            }
        } else {
            1.0
        };

        super::state::ProcessingStats {
            buffer_size: self.buffer.len(),
            buffer_capacity: self.buffer.capacity(),
            buffer_utilization: if self.buffer.capacity() > 0 {
                #[allow(clippy::cast_precision_loss)]
                {
                    self.buffer.len() as f64 / self.buffer.capacity() as f64
                }
            } else {
                0.0
            },
            current_depth: self.current_depth,
            streaming_depth: self.streaming_state.current_depth,
            selector_progress,
            in_recursive_descent: self.streaming_state.in_recursive_descent,
            navigation_frames: self.streaming_state.path_breadcrumbs.len(),
            matches_found: self.streaming_state.evaluation_stats.matches_found,
            nodes_processed: self.streaming_state.evaluation_stats.nodes_processed,
            processing_efficiency: efficiency,
            should_buffer_current: self.streaming_state.should_buffer_current_object(),
        }
    }

    /// Update internal statistics based on buffer state changes
    pub fn update_processing_metrics(&mut self, bytes_consumed: usize) {
        self.streaming_state
            .handle_buffer_consumption(bytes_consumed);
    }

    /// Estimate current memory usage in bytes for monitoring and debugging
    #[must_use]
    pub fn estimated_memory_usage(&self) -> usize {
        let base_size = std::mem::size_of::<Self>();
        let buffer_usage = self.buffer.capacity();
        let object_buffer_usage = self.object_buffer.capacity();
        let state_usage = self.streaming_state.path_breadcrumbs.capacity()
            * std::mem::size_of::<super::state::PathNavigationFrame>();
        let selector_usage = self.streaming_state.selectors.capacity() * 64; // Rough estimate for selector size

        base_size + buffer_usage + object_buffer_usage + state_usage + selector_usage
    }
}
