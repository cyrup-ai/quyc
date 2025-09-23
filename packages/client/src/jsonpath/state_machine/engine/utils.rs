//! Utility functions for the `JSONPath` state machine engine
//!
//! Contains helper functions and utilities that support the core engine functionality.

/// Utility functions for the `JSONPath` state machine engine
pub struct EngineUtils;

impl EngineUtils {
    /// Helper function to safely convert between numeric types for array indices
    pub fn safe_index_conversion(index: i64) -> Option<usize> {
        if index < 0 {
            None
        } else {
            usize::try_from(index).ok()
        }
    }

    /// Check if a given depth is within reasonable bounds to prevent stack overflow
    pub fn is_depth_reasonable(depth: usize) -> bool {
        const MAX_REASONABLE_DEPTH: usize = 1000;
        depth <= MAX_REASONABLE_DEPTH
    }

    /// Validate that a `JSONPath` selector index is within bounds
    pub fn is_selector_index_valid(index: usize, max_count: usize) -> bool {
        index < max_count
    }

    /// Helper to format navigation path for debugging
    pub fn format_navigation_path(segments: &[&str]) -> String {
        if segments.is_empty() {
            "$".to_string()
        } else {
            format!("${}", segments.join("."))
        }
    }

    /// Check if a byte represents JSON whitespace
    #[inline]
    pub fn is_json_whitespace(byte: u8) -> bool {
        matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
    }

    /// Check if a byte represents a JSON structural character
    #[inline]
    pub fn is_json_structural(byte: u8) -> bool {
        matches!(byte, b'{' | b'}' | b'[' | b']' | b':' | b',')
    }

    /// Validate that a string can be used as a JSON property name
    pub fn is_valid_property_name(name: &str) -> bool {
        !name.is_empty() && !name.contains('\0')
    }

    /// Calculate the estimated memory usage for a selector list
    pub fn estimate_selector_memory_usage(selector_count: usize) -> usize {
        const ESTIMATED_BYTES_PER_SELECTOR: usize = 64;
        selector_count * ESTIMATED_BYTES_PER_SELECTOR
    }

    /// Helper to create a bounded string for safety in navigation frames
    pub fn create_bounded_string(input: &str, max_len: usize) -> String {
        if input.len() > max_len {
            format!("{}...", &input[..max_len.saturating_sub(3)])
        } else {
            input.to_string()
        }
    }

    /// Validate that processing statistics are within reasonable bounds
    pub fn validate_stats(nodes_processed: u64, matches_found: u64) -> bool {
        matches_found <= nodes_processed && nodes_processed < u64::MAX / 2
    }

    /// Helper to safely increment counters with overflow protection
    pub fn safe_increment_counter(counter: &mut u64) -> bool {
        if *counter < u64::MAX - 1 {
            *counter += 1;
            true
        } else {
            false // Overflow would occur
        }
    }

    /// Check if two optional bounds define a valid range
    pub fn is_valid_slice_range(start: Option<i64>, end: Option<i64>) -> bool {
        match (start, end) {
            (Some(s), Some(e)) => s <= e,
            _ => true, // Open ranges are always valid
        }
    }

    /// Helper to normalize negative array indices (Python-style)
    pub fn normalize_negative_index(index: i64, array_length: usize) -> Option<usize> {
        if index < 0 {
            let abs_index = index.unsigned_abs();
            if abs_index <= array_length as u64 {
                // Use try_from for safe conversion since we've verified abs_index <= array_length
                if let Ok(abs_index_usize) = usize::try_from(abs_index) {
                    Some(array_length - abs_index_usize)
                } else {
                    None // Conversion failed unexpectedly
                }
            } else {
                None // Index out of bounds
            }
        } else {
            usize::try_from(index).ok()
        }
    }
}
