//! Buffer operation error types for safe bounds checking

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferError {
    /// Insufficient bytes available for operation
    InsufficientBytes { 
        requested: usize, 
        available: usize,
        operation: String,
    },
    /// Invalid position for buffer operation  
    InvalidPosition { 
        position: usize, 
        buffer_size: usize,
        operation: String,
    },
    /// Buffer capacity exceeded during operation
    CapacityExceeded { 
        required: usize, 
        max_capacity: usize,
        current_size: usize,
    },
    /// Buffer corruption detected
    CorruptionDetected {
        expected_state: String,
        actual_state: String,
        context: String,
    },
    /// Zero-sized operation attempt (potential logic error)
    ZeroSizeOperation {
        operation: String,
        context: String,
    },
}

impl std::fmt::Display for BufferError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BufferError::InsufficientBytes { requested, available, operation } => {
                write!(f, "Buffer operation '{}' failed: requested {} bytes, only {} available", 
                       operation, requested, available)
            }
            BufferError::InvalidPosition { position, buffer_size, operation } => {
                write!(f, "Buffer operation '{}' failed: position {} invalid for buffer size {}", 
                       operation, position, buffer_size)
            }
            BufferError::CapacityExceeded { required, max_capacity, current_size } => {
                write!(f, "Buffer capacity exceeded: need {} bytes, max {} (current: {})", 
                       required, max_capacity, current_size)
            }
            BufferError::CorruptionDetected { expected_state, actual_state, context } => {
                write!(f, "Buffer corruption in {}: expected '{}', found '{}'", 
                       context, expected_state, actual_state)
            }
            BufferError::ZeroSizeOperation { operation, context } => {
                write!(f, "Zero-size {} operation in context: {}", operation, context)
            }
        }
    }
}

impl std::error::Error for BufferError {}

/// Result type for buffer operations
pub type BufferResult<T> = Result<T, BufferError>;

/// Helper macros for common buffer error scenarios
#[macro_export]
macro_rules! insufficient_bytes {
    ($op:expr, $req:expr, $avail:expr) => {
        crate::jsonpath::buffer::error::BufferError::InsufficientBytes {
            requested: $req,
            available: $avail,
            operation: $op.to_string(),
        }
    };
}

#[macro_export]
macro_rules! invalid_position {
    ($op:expr, $pos:expr, $size:expr) => {
        crate::jsonpath::buffer::error::BufferError::InvalidPosition {
            position: $pos,
            buffer_size: $size,
            operation: $op.to_string(),
        }
    };
}