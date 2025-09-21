//! State machine processing errors
//! 
//! Extends the existing JsonPathError pattern for state machine-specific errors

use std::fmt;

/// Processing errors specific to StreamStateMachine infinite loop protection
#[derive(Debug, Clone, PartialEq)]
pub enum ProcessingError {
    /// Processing exceeded maximum allowed time
    TimeoutExceeded {
        duration_ms: u64,
        max_allowed_ms: u64,
    },
    /// Recursion depth exceeded maximum limit
    RecursionLimitExceeded {
        current_depth: usize,
        max_depth: usize,
    },
    /// Circular reference detected in JSON structure
    CycleDetected {
        offset: usize,
        hash: u64,
    },
    /// Need more data to continue processing
    IncompleteObject,
    /// Invalid state transition
    InvalidState {
        current: String,
        expected: String,
    },
}

impl fmt::Display for ProcessingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProcessingError::TimeoutExceeded { duration_ms, max_allowed_ms } => {
                write!(f, "Processing timeout: {}ms exceeded limit of {}ms", 
                       duration_ms, max_allowed_ms)
            }
            ProcessingError::RecursionLimitExceeded { current_depth, max_depth } => {
                write!(f, "Recursion limit exceeded: depth {} > max {}", 
                       current_depth, max_depth)
            }
            ProcessingError::CycleDetected { offset, hash } => {
                write!(f, "Cycle detected at offset {} (hash: 0x{:x})", offset, hash)
            }
            ProcessingError::IncompleteObject => {
                write!(f, "Incomplete object detected, need more data")
            }
            ProcessingError::InvalidState { current, expected } => {
                write!(f, "Invalid state: current '{}', expected '{}'", current, expected)
            }
        }
    }
}

impl std::error::Error for ProcessingError {}

// Integration with existing JsonPathError
impl From<ProcessingError> for crate::jsonpath::error::JsonPathError {
    fn from(err: ProcessingError) -> Self {
        crate::jsonpath::error::JsonPathError::StreamError {
            message: err.to_string(),
            state: "processing".to_string(),
            recoverable: matches!(err, ProcessingError::IncompleteObject),
        }
    }
}