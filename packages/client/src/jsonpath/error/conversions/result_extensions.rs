//! `JsonPathResult` extension trait for enhanced error handling
//!
//! Provides convenient methods for adding context and transforming errors

use crate::jsonpath::error::{JsonPathError, JsonPathResult};

/// Extension trait for `JsonPathResult` to provide context-adding methods
pub trait JsonPathResultExt<T> {
    /// Add stream processing context to a `StreamError`
    ///
    /// # Errors
    ///
    /// Returns a `JsonPathError::StreamError` when the original result contains an error,
    /// enhanced with the provided state information.
    fn with_stream_context(self, new_state: &str) -> JsonPathResult<T>;
    
    /// Add buffer operation context to errors
    ///
    /// # Errors
    ///
    /// Returns a `JsonPathError::BufferError` when the original result contains an error,
    /// enhanced with the provided operation information.
    fn with_buffer_context(self, operation: &str) -> JsonPathResult<T>;
    
    /// Add processing context to errors  
    ///
    /// # Errors
    ///
    /// Returns a `JsonPathError::ProcessingError` when the original result contains an error,
    /// enhanced with the provided context information.
    fn with_processing_context(self, context: &str) -> JsonPathResult<T>;
    
    /// Handle error by returning a default value
    fn handle_or_default(self, default_value: T) -> T;
    
    /// Handle error by logging and returning a default value
    fn handle_or_log(self, context: &str, default_value: T) -> T;
}

impl<T> JsonPathResultExt<T> for JsonPathResult<T> {
    fn with_stream_context(self, new_state: &str) -> JsonPathResult<T> {
        self.map_err(|err| match err {
            JsonPathError::StreamError { message, recoverable, .. } => {
                JsonPathError::StreamError {
                    message,
                    state: new_state.to_string(),
                    recoverable,
                }
            }
            other => JsonPathError::StreamError {
                message: format!("Original error: {other}"),
                state: new_state.to_string(), 
                recoverable: true,
            }
        })
    }

    fn with_buffer_context(self, operation: &str) -> JsonPathResult<T> {
        self.map_err(|err| match err {
            JsonPathError::BufferError { message, .. } => {
                JsonPathError::BufferError {
                    message,
                    operation: operation.to_string(),
                }
            }
            other => JsonPathError::BufferError {
                message: format!("Original error: {other}"),
                operation: operation.to_string(),
            }
        })
    }

    fn with_processing_context(self, context: &str) -> JsonPathResult<T> {
        self.map_err(|err| match err {
            JsonPathError::ProcessingError { message, .. } => {
                JsonPathError::ProcessingError {
                    message,
                    context: Some(context.to_string()),
                }
            }
            other => JsonPathError::ProcessingError {
                message: format!("Original error: {other}"),
                context: Some(context.to_string()),
            }
        })
    }

    fn handle_or_default(self, default_value: T) -> T {
        match self {
            Ok(value) => value,
            Err(_) => default_value,
        }
    }

    fn handle_or_log(self, context: &str, default_value: T) -> T {
        match self {
            Ok(value) => value,
            Err(err) => {
                log::warn!("Error in context '{context}': {err}");
                default_value
            }
        }
    }
}