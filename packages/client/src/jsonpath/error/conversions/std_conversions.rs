//! Standard library type conversions to `JsonPathError`
//!
//! From trait implementations for converting common std types into `JsonPathError` variants.

use super::super::types::JsonPathError;

/// Conversion from `serde_json::Error` to `JsonPathError`
impl From<serde_json::Error> for JsonPathError {
    fn from(error: serde_json::Error) -> Self {
        // Extract useful information from serde_json::Error
        let message = error.to_string();

        // Try to extract line/column information if available
        let line = error.line();
        if line > 0 {
            let context = format!("line {}, column {}", line, error.column());
            JsonPathError::new(
                &super::super::types::ErrorKind::InvalidJson,
                format!("{message} ({context})"),
            )
        } else {
            // Fallback to simple deserialization error
            JsonPathError::new(&super::super::types::ErrorKind::SerdeError, message)
        }
    }
}

/// Conversion from `std::io::Error` to `JsonPathError`
impl From<std::io::Error> for JsonPathError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        
        let recoverable = matches!(
            error.kind(),
            ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
        );
        
        JsonPathError::StreamError {
            message: format!("IO operation error: {error}"),
            state: "io_operation".to_string(),
            recoverable,
        }
    }
}

/// Conversion from `std::fmt::Error` to `JsonPathError`
impl From<std::fmt::Error> for JsonPathError {
    fn from(error: std::fmt::Error) -> Self {
        JsonPathError::StreamError {
            message: format!("Formatting error: {error}"),
            state: "formatting".to_string(),
            recoverable: false,
        }
    }
}

/// Conversion from `std::str::Utf8Error` to `JsonPathError`
impl From<std::str::Utf8Error> for JsonPathError {
    fn from(error: std::str::Utf8Error) -> Self {
        JsonPathError::JsonParseError {
            message: format!("invalid UTF-8 sequence: {error}"),
            position: Some(error.valid_up_to()),
        }
    }
}

/// Conversion from `std::string::FromUtf8Error` to `JsonPathError`
impl From<std::string::FromUtf8Error> for JsonPathError {
    fn from(error: std::string::FromUtf8Error) -> Self {
        let utf8_error = error.utf8_error();
        JsonPathError::JsonParseError {
            message: format!("invalid UTF-8 in string conversion: {utf8_error}"),
            position: Some(utf8_error.valid_up_to()),
        }
    }
}

/// Conversion from `std::num::ParseIntError` to `JsonPathError`
impl From<std::num::ParseIntError> for JsonPathError {
    fn from(error: std::num::ParseIntError) -> Self {
        JsonPathError::DeserializationError {
            message: format!("Parse integer error: {error}"),
            target_type: "integer".to_string(),
            json_fragment: String::new(),
        }
    }
}

/// Conversion from `std::num::ParseFloatError` to `JsonPathError`
impl From<std::num::ParseFloatError> for JsonPathError {
    fn from(error: std::num::ParseFloatError) -> Self {
        JsonPathError::DeserializationError {
            message: format!("Parse float error: {error}"),
            target_type: "float".to_string(),
            json_fragment: String::new(),
        }
    }
}

/// Conversion from `&str` to `JsonPathError`
impl From<&str> for JsonPathError {
    fn from(error: &str) -> Self {
        JsonPathError::new(
            &super::super::types::ErrorKind::ProcessingError,
            error.to_string(),
        )
    }
}

/// Conversion from `String` to `JsonPathError`
impl From<String> for JsonPathError {
    fn from(error: String) -> Self {
        JsonPathError::new(&super::super::types::ErrorKind::ProcessingError, error)
    }
}

/// Conversion from `crate::jsonpath::buffer::error::BufferError` to `JsonPathError`
impl From<crate::jsonpath::buffer::error::BufferError> for JsonPathError {
    fn from(error: crate::jsonpath::buffer::error::BufferError) -> Self {
        use crate::jsonpath::buffer::error::BufferError;

        match error {
            BufferError::InsufficientBytes {
                requested,
                available,
                operation,
            } => JsonPathError::BufferError {
                message: format!(
                    "requested {} bytes, only {} available",
                    requested, available
                ),
                operation,
            },
            BufferError::InvalidPosition {
                position,
                buffer_size,
                operation,
            } => JsonPathError::BufferError {
                message: format!(
                    "position {} invalid for buffer size {}",
                    position, buffer_size
                ),
                operation,
            },
            BufferError::CapacityExceeded {
                required,
                max_capacity,
                current_size,
            } => JsonPathError::BufferError {
                message: format!(
                    "capacity exceeded: need {} bytes, max {} (current: {})",
                    required, max_capacity, current_size
                ),
                operation: "buffer_expansion".to_string(),
            },
            BufferError::CorruptionDetected {
                expected_state,
                actual_state,
                context,
            } => JsonPathError::BufferError {
                message: format!(
                    "corruption detected: expected '{}', found '{}'",
                    expected_state, actual_state
                ),
                operation: context,
            },
            BufferError::ZeroSizeOperation { operation, context } => JsonPathError::BufferError {
                message: format!("zero-size operation in context: {}", context),
                operation,
            },
        }
    }
}
