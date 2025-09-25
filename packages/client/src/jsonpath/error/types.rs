//! JSON Path Error Types
//!
//! Core error types for JSON path processing and streaming operations.

use std::error::Error;
use std::fmt;

/// JSON Path processing error types
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// Invalid JSON syntax
    InvalidJson,
    /// Invalid JSON path expression
    InvalidPath,
    /// IO operation failed
    IoError,
    /// Serialization/deserialization error
    SerdeError,
    /// Deserialization error
    Deserialization,
    /// Generic processing error
    ProcessingError,
}

/// Main JSON Path error type
#[derive(Debug, Clone)]
pub enum JsonPathError {
    /// Invalid `JSONPath` expression error
    InvalidExpression {
        expression: String,
        message: String,
        position: Option<usize>,
    },
    /// JSON parsing error
    JsonParseError {
        message: String,
        position: Option<usize>,
    },
    /// Stream processing error
    StreamError {
        message: String,
        state: String,
        recoverable: bool,
    },
    /// Buffer operation error
    BufferError { message: String, operation: String },
    /// Deserialization error
    DeserializationError {
        message: String,
        target_type: String,
        json_fragment: String,
    },
    /// Generic processing error
    ProcessingError {
        message: String,
        context: Option<String>,
    },
    /// Unsupported feature error
    UnsupportedFeature {
        feature: String,
        context: Option<String>,
    },
    /// Recursion depth limit exceeded
    RecursionLimitExceeded {
        current_depth: usize,
        max_depth: usize,
    },
    /// Operation count limit exceeded during evaluation
    OperationLimitExceeded {
        current_operations: usize,
        max_operations: usize,
    },
    /// Cycle detected in recursive structure  
    CycleDetected { context: String, depth: usize },
    /// Recursive descent processing error
    RecursiveDescentError {
        depth: usize,
        path: String,
        source: Box<JsonPathError>,
    },
}

impl fmt::Display for JsonPathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonPathError::InvalidExpression {
                expression,
                message,
                position,
            } => Self::format_invalid_expression(f, expression, message, position.as_ref()),
            JsonPathError::JsonParseError { message, position } => {
                Self::format_json_parse_error(f, message, position.as_ref())
            }
            JsonPathError::StreamError {
                message,
                state,
                recoverable,
            } => Self::format_stream_error(f, message, state, *recoverable),
            JsonPathError::BufferError { message, operation } => {
                write!(f, "Buffer error during '{operation}': {message}")
            }
            JsonPathError::DeserializationError {
                message,
                target_type,
                json_fragment,
            } => Self::format_deserialization_error(f, message, target_type, json_fragment),
            JsonPathError::ProcessingError { message, context } => {
                Self::format_processing_error(f, message, context.as_ref())
            }
            JsonPathError::UnsupportedFeature { feature, context } => {
                Self::format_unsupported_feature(f, feature, context.as_ref())
            }
            JsonPathError::RecursionLimitExceeded {
                current_depth,
                max_depth,
            } => Self::format_recursion_limit_exceeded(f, *current_depth, *max_depth),
            JsonPathError::OperationLimitExceeded {
                current_operations,
                max_operations,
            } => Self::format_operation_limit_exceeded(f, *current_operations, *max_operations),
            JsonPathError::CycleDetected { context, depth } => {
                write!(f, "Cycle detected in '{context}' at depth {depth}")
            }
            JsonPathError::RecursiveDescentError {
                depth,
                path,
                source,
            } => write!(
                f,
                "Recursive descent error at depth {depth} in path '{path}': {source}"
            ),
        }
    }
}

impl Error for JsonPathError {}

/// Result type for JSON Path operations
pub type JsonPathResult<T> = Result<T, JsonPathError>;

impl JsonPathError {
    /// Backward compatibility method for creating `JsonPathError` with kind and message
    #[must_use]
    pub fn new(kind: &ErrorKind, message: String) -> Self {
        match *kind {
            ErrorKind::InvalidJson => Self::JsonParseError {
                message,
                position: None,
            },
            ErrorKind::InvalidPath => Self::InvalidExpression {
                expression: String::new(),
                message,
                position: None,
            },
            ErrorKind::IoError => Self::ProcessingError {
                message,
                context: Some("IO operation".to_string()),
            },
            ErrorKind::SerdeError | ErrorKind::Deserialization => Self::DeserializationError {
                message,
                target_type: "unknown".to_string(),
                json_fragment: String::new(),
            },
            ErrorKind::ProcessingError => Self::ProcessingError {
                message,
                context: None,
            },
        }
    }

    pub fn invalid_json(msg: impl Into<String>) -> Self {
        Self::JsonParseError {
            message: msg.into(),
            position: None,
        }
    }

    pub fn invalid_path(msg: impl Into<String>) -> Self {
        Self::InvalidExpression {
            expression: String::new(),
            message: msg.into(),
            position: None,
        }
    }

    pub fn io_error(msg: impl Into<String>) -> Self {
        Self::ProcessingError {
            message: msg.into(),
            context: Some("IO operation".to_string()),
        }
    }

    pub fn serde_error(msg: impl Into<String>) -> Self {
        Self::DeserializationError {
            message: msg.into(),
            target_type: "unknown".to_string(),
            json_fragment: String::new(),
        }
    }

    pub fn processing_error(msg: impl Into<String>) -> Self {
        Self::ProcessingError {
            message: msg.into(),
            context: None,
        }
    }

    pub fn invalid_index(msg: impl Into<String>) -> Self {
        Self::InvalidExpression {
            expression: String::new(),
            message: msg.into(),
            position: None,
        }
    }

    #[must_use]
    pub fn invalid_expression_simple(kind: &str, msg: &str, position: Option<usize>) -> Self {
        Self::InvalidExpression {
            expression: kind.to_string(),
            message: msg.to_string(),
            position,
        }
    }

    #[must_use]
    pub fn buffer_underflow() -> Self {
        Self::BufferError {
            message: "Buffer underflow during JSON parsing".to_string(),
            operation: "read".to_string(),
        }
    }

    #[must_use]
    pub fn unexpected_byte(byte: char) -> Self {
        Self::JsonParseError {
            message: format!("Unexpected byte: '{byte}'"),
            position: None,
        }
    }

    #[must_use]
    pub fn invalid_utf8() -> Self {
        Self::JsonParseError {
            message: "Invalid UTF-8 sequence".to_string(),
            position: None,
        }
    }

    #[must_use]
    pub fn unexpected_end_of_input() -> Self {
        Self::JsonParseError {
            message: "Unexpected end of input".to_string(),
            position: None,
        }
    }

    #[must_use]
    pub fn invalid_number() -> Self {
        Self::JsonParseError {
            message: "Invalid number format".to_string(),
            position: None,
        }
    }

    #[must_use]
    pub fn recursion_limit_exceeded(current_depth: usize, max_depth: usize) -> Self {
        Self::RecursionLimitExceeded {
            current_depth,
            max_depth,
        }
    }

    #[must_use]
    pub fn cycle_detected(context: impl Into<String>, depth: usize) -> Self {
        Self::CycleDetected {
            context: context.into(),
            depth,
        }
    }

    #[must_use]
    pub fn recursive_descent_error(
        depth: usize,
        path: impl Into<String>,
        source: JsonPathError,
    ) -> Self {
        Self::RecursiveDescentError {
            depth,
            path: path.into(),
            source: Box::new(source),
        }
    }

    // Helper methods for formatting error messages
    fn format_invalid_expression(
        f: &mut fmt::Formatter<'_>,
        expression: &str,
        message: &str,
        position: Option<&usize>,
    ) -> fmt::Result {
        if let Some(pos) = position {
            write!(
                f,
                "Invalid JSONPath expression '{expression}' at position {pos}: {message}"
            )
        } else {
            write!(f, "Invalid JSONPath expression '{expression}': {message}")
        }
    }

    fn format_json_parse_error(
        f: &mut fmt::Formatter<'_>,
        message: &str,
        position: Option<&usize>,
    ) -> fmt::Result {
        if let Some(pos) = position {
            write!(f, "JSON parse error at position {pos}: {message}")
        } else {
            write!(f, "JSON parse error: {message}")
        }
    }

    fn format_stream_error(
        f: &mut fmt::Formatter<'_>,
        message: &str,
        state: &str,
        recoverable: bool,
    ) -> fmt::Result {
        if recoverable {
            write!(f, "Stream error in state '{state}' (recoverable): {message}")
        } else {
            write!(f, "Stream error in state '{state}': {message}")
        }
    }

    fn format_deserialization_error(
        f: &mut fmt::Formatter<'_>,
        message: &str,
        target_type: &str,
        json_fragment: &str,
    ) -> fmt::Result {
        write!(
            f,
            "Deserialization error for type '{target_type}' from '{json_fragment}': {message}"
        )
    }

    fn format_processing_error(
        f: &mut fmt::Formatter<'_>,
        message: &str,
        context: Option<&String>,
    ) -> fmt::Result {
        if let Some(ctx) = context {
            write!(f, "Processing error in context '{ctx}': {message}")
        } else {
            write!(f, "Processing error: {message}")
        }
    }

    fn format_unsupported_feature(
        f: &mut fmt::Formatter<'_>,
        feature: &str,
        context: Option<&String>,
    ) -> fmt::Result {
        if let Some(ctx) = context {
            write!(
                f,
                "Unsupported feature '{feature}' in context '{ctx}': feature not implemented"
            )
        } else {
            write!(f, "Unsupported feature '{feature}': feature not implemented")
        }
    }

    fn format_recursion_limit_exceeded(
        f: &mut fmt::Formatter<'_>,
        current_depth: usize,
        max_depth: usize,
    ) -> fmt::Result {
        write!(
            f,
            "Recursion limit exceeded: depth {current_depth} exceeds maximum {max_depth}"
        )
    }

    fn format_operation_limit_exceeded(
        f: &mut fmt::Formatter<'_>,
        current_operations: usize,
        max_operations: usize,
    ) -> fmt::Result {
        write!(
            f,
            "Operation limit exceeded: {current_operations} operations exceeds maximum {max_operations}"
        )
    }
}
