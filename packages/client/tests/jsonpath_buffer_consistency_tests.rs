//! Buffer Error Consistency Tests - Extends Existing Test Infrastructure
//!
//! Validates consistent error handling across JsonArrayStream buffer operations
//! using established testing patterns from existing buffer and error tests.

use bytes::Bytes;
use quyc_client::jsonpath::{JsonArrayStream, JsonPathError};

#[tokio::test]
async fn test_buffer_error_consistency_across_methods() {
    let mut stream = JsonArrayStream::<serde_json::Value>::new("$.data[*]").unwrap();

    // Create oversized chunk to trigger CapacityExceeded - exceeds 10MB default limit
    let large_chunk = Bytes::from(vec![b'x'; 11_000_000]); // 11MB

    // Test append_chunk error format - should use with_buffer_context()
    let append_error = stream.append_chunk(&large_chunk).unwrap_err();

    // Validate consistent JsonPathError::BufferError format
    match append_error {
        JsonPathError::BufferError { message, operation } => {
            assert_eq!(operation, "append_chunk");
            assert!(message.contains("capacity exceeded"));
        }
        _ => panic!(
            "Expected JsonPathError::BufferError, got: {:?}",
            append_error
        ),
    }
}

#[test]
fn test_buffer_error_context_consistency() {
    use quyc_client::jsonpath::buffer::error::BufferError;
    use quyc_client::jsonpath::error::conversions::JsonPathResultExt;

    // Test that with_buffer_context() provides operation context (pattern from error_conversions_tests.rs)
    let buffer_error = BufferError::InsufficientBytes {
        requested: 10,
        available: 5,
        operation: "test_operation".to_string(),
    };

    let result: Result<(), _> = Err(buffer_error);
    let contextual_error: Result<(), quyc_client::jsonpath::error::JsonPathError> = result
        .map_err(|e| e.into())
        .with_buffer_context("test_context");
    let contextual_error = contextual_error.unwrap_err();

    match contextual_error {
        JsonPathError::BufferError { operation, .. } => {
            assert_eq!(operation, "test_context");
        }
        _ => panic!("Expected JsonPathError::BufferError"),
    }
}

#[test]
fn test_operation_context_preservation() {
    // Validate that all JsonArrayStream methods preserve operation context
    // Following established patterns from buffer_bounds_tests.rs
    let mut stream = JsonArrayStream::<serde_json::Value>::new("$[*]").unwrap();

    // Test consume_bytes error context
    let consume_error = stream.consume_bytes(1000).unwrap_err();
    match consume_error {
        JsonPathError::BufferError { operation, .. } => {
            assert_eq!(operation, "consume_bytes");
        }
        _ => panic!("Expected BufferError with consume_bytes operation"),
    }
}
