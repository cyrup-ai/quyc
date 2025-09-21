//! Tests for error conversion implementations
//!
//! Comprehensive test coverage for all conversion traits and helper methods.

use quyc_client::jsonpath::error::JsonPathError;
use quyc_client::jsonpath::error::conversions::IntoJsonPathError;

use std::io::{Error as IoError, ErrorKind};

#[test]
fn test_serde_json_error_conversion() {
    let json_str = r#"{"invalid": json,}"#;
    let serde_error = serde_json::from_str::<serde_json::Value>(json_str).unwrap_err();
    let jsonpath_error: JsonPathError = serde_error.into();

    match jsonpath_error {
        JsonPathError::JsonParseError { message, .. } => {
            assert!(message.contains("expected"));
        }
        JsonPathError::DeserializationError { message, .. } => {
            assert!(message.contains("expected"));
        }
        _ => panic!("Expected JsonParseError or Deserialization variant"),
    }
}

#[test]
fn test_io_error_conversion_recoverable() {
    let io_error = IoError::new(ErrorKind::Interrupted, "operation interrupted");
    let jsonpath_error: JsonPathError = io_error.into();

    match jsonpath_error {
        JsonPathError::StreamError {
            message,
            state,
            recoverable,
        } => {
            assert!(message.contains("interrupted"));
            assert_eq!(state, "io_operation");
            assert!(recoverable);
        }
        _ => panic!("Expected StreamError variant"),
    }
}

#[test]
fn test_io_error_conversion_unrecoverable() {
    let io_error = IoError::new(ErrorKind::PermissionDenied, "access denied");
    let jsonpath_error: JsonPathError = io_error.into();

    match jsonpath_error {
        JsonPathError::StreamError {
            message,
            state,
            recoverable,
        } => {
            assert!(message.contains("access denied"));
            assert_eq!(state, "io_operation");
            assert!(!recoverable);
        }
        _ => panic!("Expected StreamError variant"),
    }
}

#[test]
fn test_fmt_error_conversion() {
    let fmt_error = std::fmt::Error;
    let jsonpath_error: JsonPathError = fmt_error.into();

    match jsonpath_error {
        JsonPathError::StreamError {
            state, recoverable, ..
        } => {
            assert_eq!(state, "formatting");
            assert!(!recoverable);
        }
        _ => panic!("Expected StreamError variant"),
    }
}

#[test]
fn test_utf8_error_conversion() {
    let invalid_utf8 = b"\xFF\xFE";
    #[allow(invalid_from_utf8)]
    let utf8_error = std::str::from_utf8(invalid_utf8).unwrap_err();
    let jsonpath_error: JsonPathError = utf8_error.into();

    match jsonpath_error {
        JsonPathError::JsonParseError { message, position } => {
            assert!(message.contains("invalid UTF-8"));
            assert_eq!(position, Some(0));
        }
        _ => panic!("Expected JsonParseError variant"),
    }
}

#[test]
fn test_from_utf8_error_conversion() {
    let invalid_utf8 = vec![0xFF, 0xFE];
    let from_utf8_error = String::from_utf8(invalid_utf8).unwrap_err();
    let jsonpath_error: JsonPathError = from_utf8_error.into();

    match jsonpath_error {
        JsonPathError::JsonParseError { message, position } => {
            assert!(message.contains("invalid UTF-8"));
            assert_eq!(position, Some(0));
        }
        _ => panic!("Expected JsonParseError variant"),
    }
}

#[test]
fn test_parse_int_error_conversion() {
    let parse_error = "not_a_number".parse::<i32>().unwrap_err();
    let jsonpath_error: JsonPathError = parse_error.into();

    match jsonpath_error {
        JsonPathError::DeserializationError {
            message,
            target_type,
            ..
        } => {
            assert!(message.contains("invalid digit"));
            assert_eq!(target_type, "integer");
        }
        _ => panic!("Expected DeserializationError variant"),
    }
}

#[test]
fn test_parse_float_error_conversion() {
    let parse_error = "not_a_float".parse::<f64>().unwrap_err();
    let jsonpath_error: JsonPathError = parse_error.into();

    match jsonpath_error {
        JsonPathError::DeserializationError {
            message,
            target_type,
            ..
        } => {
            assert!(message.contains("invalid float"));
            assert_eq!(target_type, "float");
        }
        _ => panic!("Expected DeserializationError variant"),
    }
}

#[test]
fn test_into_jsonpath_error_trait() {
    let result: Result<i32, std::io::Error> =
        Err(IoError::new(ErrorKind::NotFound, "file not found"));
    let jsonpath_result = result.into_jsonpath_error("file_reading");

    assert!(jsonpath_result.is_err());
    match jsonpath_result.unwrap_err() {
        JsonPathError::StreamError { message, state, .. } => {
            assert!(message.contains("file not found"));
            assert_eq!(state, "file_reading");
        }
        _ => panic!("Expected StreamError variant"),
    }
}

#[test]
fn test_map_jsonpath_error_trait() {
    let result: Result<i32, &str> = Err("custom error");
    let jsonpath_result = result
        .map_jsonpath_error(|| JsonPathError::unsupported_feature("test feature", None::<String>));

    assert!(jsonpath_result.is_err());
    match jsonpath_result.unwrap_err() {
        JsonPathError::UnsupportedFeature { feature, .. } => {
            assert_eq!(feature, "test feature");
        }
        _ => panic!("Expected UnsupportedFeature variant"),
    }
}

#[test]
fn test_from_serde_with_context() {
    let json_str = r#"{"key": "not_a_number"}"#;
    let serde_error = serde_json::from_str::<i32>(json_str).unwrap_err();
    let jsonpath_error =
        JsonPathError::from_serde_with_context(&serde_error, r#"{"key": "not_a_number"}"#, "i32");

    match jsonpath_error {
        JsonPathError::DeserializationError {
            message,
            json_fragment,
            target_type,
        } => {
            assert!(message.contains("invalid type"));
            assert_eq!(json_fragment, r#"{"key": "not_a_number"}"#);
            assert_eq!(target_type, "i32");
        }
        _ => panic!("Expected DeserializationError variant"),
    }
}

#[test]
fn test_from_io_with_context() {
    let io_error = IoError::new(ErrorKind::UnexpectedEof, "unexpected end");
    let jsonpath_error = JsonPathError::from_io_with_context(&io_error, "stream_processing");

    match jsonpath_error {
        JsonPathError::StreamError {
            message,
            state,
            recoverable,
        } => {
            assert!(message.contains("unexpected end"));
            assert_eq!(state, "stream_processing");
            assert!(!recoverable);
        }
        _ => panic!("Expected StreamError variant"),
    }
}

#[test]
fn test_buffer_error_insufficient_bytes_conversion() {
    use quyc_client::jsonpath::buffer::error::BufferError;

    let buffer_error = BufferError::InsufficientBytes {
        requested: 10,
        available: 5,
        operation: "consume".to_string(),
    };
    let jsonpath_error: JsonPathError = buffer_error.into();

    match jsonpath_error {
        JsonPathError::BufferError { message, operation } => {
            assert!(message.contains("requested 10 bytes, only 5 available"));
            assert_eq!(operation, "consume");
        }
        _ => panic!("Expected BufferError variant"),
    }
}

#[test]
fn test_buffer_error_invalid_position_conversion() {
    use quyc_client::jsonpath::buffer::error::BufferError;

    let buffer_error = BufferError::InvalidPosition {
        position: 15,
        buffer_size: 10,
        operation: "seek".to_string(),
    };
    let jsonpath_error: JsonPathError = buffer_error.into();

    match jsonpath_error {
        JsonPathError::BufferError { message, operation } => {
            assert!(message.contains("position 15 invalid for buffer size 10"));
            assert_eq!(operation, "seek");
        }
        _ => panic!("Expected BufferError variant"),
    }
}

#[test]
fn test_buffer_error_capacity_exceeded_conversion() {
    use quyc_client::jsonpath::buffer::error::BufferError;

    let buffer_error = BufferError::CapacityExceeded {
        required: 2048,
        max_capacity: 1024,
        current_size: 800,
    };
    let jsonpath_error: JsonPathError = buffer_error.into();

    match jsonpath_error {
        JsonPathError::BufferError { message, operation } => {
            assert!(
                message.contains("capacity exceeded: need 2048 bytes, max 1024 (current: 800)")
            );
            assert_eq!(operation, "buffer_expansion");
        }
        _ => panic!("Expected BufferError variant"),
    }
}

#[test]
fn test_buffer_error_corruption_detected_conversion() {
    use quyc_client::jsonpath::buffer::error::BufferError;

    let buffer_error = BufferError::CorruptionDetected {
        expected_state: "valid_json".to_string(),
        actual_state: "corrupted_data".to_string(),
        context: "stream_processing".to_string(),
    };
    let jsonpath_error: JsonPathError = buffer_error.into();

    match jsonpath_error {
        JsonPathError::BufferError { message, operation } => {
            assert!(
                message
                    .contains("corruption detected: expected 'valid_json', found 'corrupted_data'")
            );
            assert_eq!(operation, "stream_processing");
        }
        _ => panic!("Expected BufferError variant"),
    }
}

#[test]
fn test_buffer_error_zero_size_operation_conversion() {
    use quyc_client::jsonpath::buffer::error::BufferError;

    let buffer_error = BufferError::ZeroSizeOperation {
        operation: "read".to_string(),
        context: "streaming_parser".to_string(),
    };
    let jsonpath_error: JsonPathError = buffer_error.into();

    match jsonpath_error {
        JsonPathError::BufferError { message, operation } => {
            assert!(message.contains("zero-size operation in context: streaming_parser"));
            assert_eq!(operation, "read");
        }
        _ => panic!("Expected BufferError variant"),
    }
}
