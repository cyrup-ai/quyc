//! JSON Path Streaming Tests
//!
//! Tests for the JSONPath streaming functionality, moved from src/json_path/mod.rs

use bytes::Bytes;
use quyc_client::jsonpath::JsonArrayStream;
use serde::{Deserialize, Serialize};
use ystream::prelude::MessageChunk;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize, Default)]
#[allow(dead_code)]
struct TestModel {
    id: String,
    value: i32,
}

impl MessageChunk for TestModel {
    fn bad_chunk(error: String) -> Self {
        TestModel {
            id: error,
            value: -1,
        }
    }

    fn error(&self) -> Option<&str> {
        if self.value == -1 {
            Some(&self.id)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod streaming_tests {
    use super::*;

    #[test]
    fn test_jsonpath_stream_creation() {
        let _stream = JsonArrayStream::<TestModel>::new("$.data[*]")
            .expect("Valid JSONPath expression should compile successfully");
        // Stream creation now always succeeds, invalid paths are handled internally

        let _invalid_stream = JsonArrayStream::<TestModel>::new("$.invalid[syntax")
            .expect("Valid JSONPath expression should compile successfully");
        // Invalid JSONPath expressions are handled via error emission, stream creation still succeeds
    }

    #[test]
    fn test_simple_array_streaming() {
        let mut stream = JsonArrayStream::<TestModel>::new("$[*]")
            .expect("Valid JSONPath expression should compile successfully");

        let json_data = r#"[{"id":"test1","value":42},{"id":"test2","value":24}]"#;
        let chunk = Bytes::from(json_data);

        let results: Vec<_> = stream.process_chunk_sync(&chunk);
        assert_eq!(results.len(), 2);

        let first = &results[0];
        assert_eq!(first.id, "test1");
        assert_eq!(first.value, 42);
    }

    #[test]
    fn test_nested_object_streaming() {
        let mut stream = JsonArrayStream::<TestModel>::new("$.data[*]")
            .expect("Valid JSONPath expression should compile successfully");

        let json_data = r#"{"data":[{"id":"nested1","value":100}],"meta":"info"}"#;
        let chunk = Bytes::from(json_data);

        let results: Vec<_> = stream.process_chunk_sync(&chunk);
        assert_eq!(results.len(), 1);

        let item = &results[0];
        assert_eq!(item.id, "nested1");
        assert_eq!(item.value, 100);
    }
}
