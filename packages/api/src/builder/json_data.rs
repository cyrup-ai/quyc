//! JSON data handling with ownership semantics and zero allocation design
//!
//! This module provides the `IntoJsonData` trait system for elegant JSON serialization
//! with ownership-based APIs that avoid unnecessary borrowing.

use bytes::Bytes;
use crate::builder::core::ContentType;

/// Comprehensive error types for JSON data processing
#[derive(Debug, Clone)]
pub enum JsonError {
    /// Serialization failed for serde types
    SerializationFailed {
        error: String,
    },
    /// Empty input provided
    EmptyInput,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JsonError::SerializationFailed { error } => {
                write!(f, "JSON serialization failed: {error}")
            },
            JsonError::EmptyInput => {
                write!(f, "Empty JSON input provided")
            },
        }
    }
}

impl std::error::Error for JsonError {}

/// Result type for JSON data operations
pub type JsonResult<T> = Result<T, JsonError>;

/// Core trait for polymorphic JSON data conversion with ownership semantics
///
/// This trait enables elegant, fluent API for JSON serialization while
/// maintaining blazing-fast performance through zero allocation where possible.
/// Accepts any serde-serializable type for maximum flexibility.
pub trait IntoJsonData {
    /// Convert input to JSON-encoded bytes with Content-Type detection
    ///
    /// # Returns
    /// - `Ok((bytes, content_type))` - Successfully encoded JSON data
    /// - `Err(JsonError)` - Conversion failed with detailed error information
    ///
    /// # Performance
    /// Implementations prioritize zero allocation and inlined fast paths for
    /// optimal performance in high-throughput scenarios.
    /// Convert input to JSON-encoded bytes with Content-Type detection
    ///
    /// # Errors
    /// Returns `JsonError` if:
    /// - Input is empty
    /// - JSON serialization fails
    fn into_json_data(self) -> JsonResult<(Bytes, ContentType)>;
}

/// High-performance serde implementation for all serializable types
/// 
/// This implementation accepts any type that implements Serialize, providing
/// maximum flexibility for JSON data handling. No auto traits or exclusions needed.
impl<T> IntoJsonData for T 
where 
    T: serde::Serialize,
{
    #[inline]
    fn into_json_data(self) -> JsonResult<(Bytes, ContentType)> {
        match serde_json::to_vec(&self) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    Err(JsonError::EmptyInput)
                } else {
                    Ok((Bytes::from(bytes), ContentType::ApplicationJson))
                }
            },
            Err(e) => Err(JsonError::SerializationFailed { 
                error: e.to_string() 
            }),
        }
    }
}





#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;

    #[derive(Serialize)]
    struct TestData {
        id: u32,
        active: bool,
        score: f64,
    }

    #[test]
    fn test_serde_json_data() {
        let data = TestData {
            id: 42,
            active: true,
            score: 95.5,
        };
        let result = data.into_json_data();
        assert!(result.is_ok());
        let (bytes, content_type) = result.unwrap();
        assert_eq!(content_type, ContentType::ApplicationJson);
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_serde_with_primitives() {
        #[derive(Serialize)]
        struct Primitives {
            count: u32,
            rate: f64,
            enabled: bool,
        }
        
        let data = Primitives {
            count: 100,
            rate: std::f64::consts::PI,
            enabled: true,
        };
        let result = data.into_json_data();
        assert!(result.is_ok());
    }
}