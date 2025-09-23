//! Comprehensive Buffer Bounds Checking Tests
//!
//! Tests for all buffer operation failure scenarios and edge cases

use bytes::Bytes;
use quyc_client::jsonpath::buffer::error::BufferError;
use quyc_client::jsonpath::error::JsonPathError;
use quyc_client::jsonpath::{JsonArrayStream, StreamBuffer};

#[cfg(test)]
mod buffer_bounds_tests {
    use super::*;

    #[test]
    fn test_consume_more_than_available() {
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("hello"));

        // Attempt to consume more bytes than available
        let result = buffer.consume(10);
        assert!(result.is_err());

        match result.unwrap_err() {
            BufferError::InsufficientBytes {
                requested,
                available,
                ..
            } => {
                assert_eq!(requested, 10);
                assert_eq!(available, 5);
            }
            _ => panic!("Expected InsufficientBytes error"),
        }
    }

    #[test]
    fn test_consume_zero_bytes() {
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("hello"));

        let result = buffer.consume(0);
        assert!(result.is_err());

        match result.unwrap_err() {
            BufferError::ZeroSizeOperation { operation, .. } => {
                assert_eq!(operation, "consume");
            }
            _ => panic!("Expected ZeroSizeOperation error"),
        }
    }

    #[test]
    fn test_peek_beyond_bounds() {
        let buffer = StreamBuffer::new();
        // Empty buffer, any peek should fail

        let result = buffer.peek_bytes(0, 5);
        assert!(result.is_err());

        match result.unwrap_err() {
            BufferError::InsufficientBytes { .. } => {}
            _ => panic!("Expected InsufficientBytes error"),
        }
    }
    #[test]
    fn test_peek_invalid_offset() {
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("hello"));

        let result = buffer.peek_bytes(10, 1);
        assert!(result.is_err());

        match result.unwrap_err() {
            BufferError::InvalidPosition {
                position,
                buffer_size,
                ..
            } => {
                assert_eq!(position, 10);
                assert_eq!(buffer_size, 5);
            }
            _ => panic!("Expected InvalidPosition error"),
        }
    }

    #[test]
    fn test_capacity_exceeded() {
        // Create buffer with very small maximum capacity (1KB = 1024 bytes)
        let mut buffer = StreamBuffer::with_memory_limit(10, 1); // 1MB max, but we'll test with smaller chunks

        // Try to add data that exceeds maximum capacity (2MB > 1MB limit)
        let large_chunk = vec![b'x'; 2_000_000]; // 2MB
        let result = buffer.extend_from_slice(&large_chunk);

        assert!(result.is_err());
        match result.unwrap_err() {
            BufferError::CapacityExceeded {
                required,
                max_capacity,
                ..
            } => {
                assert!(required > max_capacity);
                assert_eq!(max_capacity, 1024 * 1024); // 1MB
            }
            _ => panic!("Expected CapacityExceeded error"),
        }
    }

    #[test]
    fn test_json_array_stream_error_propagation() {
        let mut stream = JsonArrayStream::<serde_json::Value>::new("$[*]").expect("Valid JSONPath");

        // Add some data
        let _ = stream.append_chunk(&Bytes::from(r#"[{"test": 1}]"#));

        // Try to consume more than available - should propagate buffer error
        let result = stream.consume_bytes(1000);
        assert!(result.is_err());

        match result.unwrap_err() {
            JsonPathError::BufferError { message, operation } => {
                assert!(message.contains("requested 1000 bytes"));
                assert_eq!(operation, "consume_bytes");
            }
            _ => panic!("Expected BufferError propagation"),
        }
    }
    #[test]
    fn test_bounds_checking_preserves_data_integrity() {
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("hello world"));

        // Valid consume operation
        buffer.consume(5).expect("Valid consume should succeed");
        assert_eq!(buffer.current_size(), 6);

        // Invalid consume should not affect buffer state
        let initial_size = buffer.current_size();
        let result = buffer.consume(10);
        assert!(result.is_err());
        assert_eq!(buffer.current_size(), initial_size); // Buffer unchanged

        // Buffer should still be usable
        buffer
            .consume(3)
            .expect("Buffer should still be functional");
        assert_eq!(buffer.current_size(), 3);
    }

    #[test]
    fn test_concurrent_bounds_violations() {
        // Test multiple rapid bounds violations don't corrupt state
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("test"));

        // Multiple failed operations
        for i in 5..15 {
            let result = buffer.consume(i);
            assert!(result.is_err(), "Consume {} should fail", i);
        }

        // Buffer should maintain correct state
        assert_eq!(buffer.current_size(), 4);

        // Should still work correctly
        buffer.consume(2).expect("Valid operation should work");
        assert_eq!(buffer.current_size(), 2);
    }

    #[test]
    fn test_error_message_quality() {
        let mut buffer = StreamBuffer::new();
        buffer.append_chunk(&Bytes::from("test"));

        let result = buffer.consume(10);
        let error = result.unwrap_err();
        let message = error.to_string();

        // Error message should be descriptive and contain relevant context
        assert!(message.contains("requested 10 bytes"));
        assert!(message.contains("only 4 available"));
        assert!(message.contains("consume"));
    }
}
#[cfg(test)]
mod performance_bounds_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_bounds_checking_performance_overhead() {
        let mut buffer = StreamBuffer::with_capacity(1024);
        let test_data = Bytes::from(vec![b'x'; 100]);

        // Fill buffer
        for _ in 0..10 {
            buffer.append_chunk(&test_data);
        }

        // Measure performance of bounds checking
        let start = Instant::now();
        for _ in 0..1000 {
            // Valid operation should be fast
            buffer.consume(10).expect("Valid consume");
            buffer.append_chunk(&Bytes::from("test data!"));
        }
        let duration = start.elapsed();

        // Bounds checking should add minimal overhead
        assert!(
            duration.as_millis() < 100,
            "Bounds checking overhead too high: {}ms",
            duration.as_millis()
        );
    }
}
