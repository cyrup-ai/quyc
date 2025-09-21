//! Helper traits for error conversion and context management
//!
//! Provides utility traits for converting Results to `JsonPathError` with additional context.

use std::io;

use super::super::types::{ErrorKind, JsonPathError};

/// Trait for converting IO errors to `JsonPathError`
pub trait FromIo {
    fn from_io(error: io::Error) -> JsonPathError;
}

/// Trait for converting Serde errors to `JsonPathError`  
pub trait FromSerde {
    fn from_serde(error: serde_json::Error) -> JsonPathError;
}

impl FromIo for JsonPathError {
    fn from_io(error: io::Error) -> JsonPathError {
        JsonPathError::new(&ErrorKind::IoError, error.to_string())
    }
}

impl FromSerde for JsonPathError {
    fn from_serde(error: serde_json::Error) -> JsonPathError {
        JsonPathError::new(&ErrorKind::SerdeError, error.to_string())
    }
}

/// Helper trait for converting Results to `JsonPathError`
pub trait IntoJsonPathError<T> {
    /// Converts a Result into `JsonPathError` with context
    fn into_jsonpath_error(self, context: &str) -> Result<T, JsonPathError>;

    /// Converts a Result into `JsonPathError` with custom error mapping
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

            // Add context information if it's a processing error with IO context
            match error {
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
