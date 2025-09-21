//! Helper traits and utilities for error conversion
//!
//! Provides convenient traits and specialized methods for converting errors with context.

use super::super::types::JsonPathError;

/// Helper trait for converting Results to `JsonPathError`
pub trait IntoJsonPathError<T> {
    /// Converts a Result into `JsonPathError` with context
    ///
    /// # Errors
    ///
    /// Returns a `JsonPathError` when the original result contains an error,
    /// enhanced with the provided context information.
    fn into_jsonpath_error(self, context: &str) -> Result<T, JsonPathError>;

    /// Converts a Result into `JsonPathError` with custom error mapping
    ///
    /// # Errors
    ///
    /// Returns a `JsonPathError` when the original result contains an error,
    /// using the provided closure to generate the specific error variant.
    fn map_jsonpath_error<F>(self, f: F) -> Result<T, JsonPathError>
    where
        F: FnOnce() -> JsonPathError;
}

impl<T, E> IntoJsonPathError<T> for Result<T, E>
where
    E: Into<JsonPathError>,
{
    fn into_jsonpath_error(self, context: &str) -> Result<T, JsonPathError> {
        self.map_err(|e| {
            let error = e.into();

            // Add context information based on error type
            match error {
                JsonPathError::StreamError { message, recoverable, .. } => {
                    JsonPathError::StreamError {
                        message,
                        state: context.to_string(),
                        recoverable,
                    }
                }
                JsonPathError::ProcessingError { message, context: Some(ctx) } 
                    if ctx == "IO operation" => {
                    JsonPathError::ProcessingError {
                        message: format!("{context}: {message}"),
                        context: Some(ctx),
                    }
                }
                other => other,
            }
        })
    }

    fn map_jsonpath_error<F>(self, f: F) -> Result<T, JsonPathError>
    where
        F: FnOnce() -> JsonPathError,
    {
        self.map_err(|_| f())
    }
}

/// Specialized conversions for common scenarios
impl JsonPathError {
    /// Creates a `JsonPathError` from a `serde_json::Error` with additional context
    #[must_use] 
    pub fn from_serde_with_context(
        error: &serde_json::Error,
        json_fragment: &str,
        target_type: &str,
    ) -> Self {
        Self::DeserializationError {
            message: error.to_string(),
            target_type: target_type.to_string(),
            json_fragment: json_fragment.to_string(),
        }
    }

    /// Creates a `JsonPathError` from an IO error with stream context
    #[must_use] 
    pub fn from_io_with_context(error: &std::io::Error, state: &str) -> Self {
        use std::io::ErrorKind;
        
        let recoverable = matches!(
            error.kind(),
            ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
        );
        
        JsonPathError::StreamError {
            message: format!("IO error in state '{state}': {error}"),
            state: state.to_string(),
            recoverable,
        }
    }
}
