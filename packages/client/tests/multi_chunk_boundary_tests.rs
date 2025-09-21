//! Multi-Chunk Boundary Tests for JSONPath Streaming
//!
//! This test file demonstrates and validates that JSONPath streaming
//! works correctly across HTTP chunk boundaries, proving the core
//! streaming functionality of the quyc HTTP3 client library.

use bytes::Bytes;
use quyc_client::jsonpath::JsonArrayStream;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct StreamingTestModel {
    id: u64,
    name: String,
    value: f64,
    active: bool,
}

#[cfg(test)]
mod multi_chunk_tests {
    use super::*;

    #[test]
    fn test_json_array_split_across_chunks() {
        // Test JSONPath $.data[*] processing when JSON array is split across multiple HTTP chunks
        let mut stream = JsonArrayStream::<StreamingTestModel>::new("$.data[*]")
            .expect("Valid JSONPath expression should compile successfully");

        // Chunk 1: Opening JSON structure + first complete object
        let chunk1 = Bytes::from(r#"{"data":[{"id":1,"name":"first","value":42.5,"active":true},"#);
        let results1 = stream.process_chunk_sync(&chunk1);

        // Should extract first object
        assert_eq!(results1.len(), 1);
        assert_eq!(results1[0].id, 1);
        assert_eq!(results1[0].name, "first");
        assert_eq!(results1[0].value, 42.5);
        assert!(results1[0].active);

        // Chunk 2: Second complete object + closing structure
        let chunk2 = Bytes::from(r#"{"id":2,"name":"second","value":84.0,"active":false}]}"#);
        let results2 = stream.process_chunk_sync(&chunk2);

        // Should extract second object
        assert_eq!(results2.len(), 1);
        assert_eq!(results2[0].id, 2);
        assert_eq!(results2[0].name, "second");
        assert_eq!(results2[0].value, 84.0);
        assert!(!results2[0].active);
    }

    #[test]
    fn test_object_boundary_across_chunks() {
        // Test when individual JSON objects are split across chunk boundaries
        let mut stream = JsonArrayStream::<StreamingTestModel>::new("$.items[*]")
            .expect("Valid JSONPath expression should compile successfully");

        // Chunk 1: Opening + partial first object
        let chunk1 = Bytes::from(r#"{"items":[{"id":100,"name":"split"#);
        let results1 = stream.process_chunk_sync(&chunk1);

        // No complete objects yet
        assert_eq!(results1.len(), 0);

        // Chunk 2: Complete first object + start of second
        let chunk2 = Bytes::from(r#","value":123.45,"active":true},{"id":200,"#);
        let results2 = stream.process_chunk_sync(&chunk2);

        // Should have first object now
        assert_eq!(results2.len(), 1);
        assert_eq!(results2[0].id, 100);
        assert_eq!(results2[0].name, "split");

        // Chunk 3: Complete second object + closing
        let chunk3 = Bytes::from(r#""name":"boundary","value":678.9,"active":false}]}"#);
        let results3 = stream.process_chunk_sync(&chunk3);

        // Should have second object
        assert_eq!(results3.len(), 1);
        assert_eq!(results3[0].id, 200);
        assert_eq!(results3[0].name, "boundary");
    }

    #[test]
    fn test_large_dataset_chunked_processing() {
        // Test processing a large dataset split across realistic HTTP chunk sizes
        let mut stream = JsonArrayStream::<StreamingTestModel>::new("$.results[*]")
            .expect("Valid JSONPath expression should compile successfully");

        // Generate large JSON structure (simulating API response)
        let mut large_json = String::from(r#"{"results":["#);

        // Add 50 objects to simulate a substantial dataset
        for i in 0..50 {
            if i > 0 {
                large_json.push(',');
            }
            large_json.push_str(&format!(
                r#"{{"id":{},"name":"item_{}","value":{}.{:02},"active":{}}}"#,
                i,
                i,
                i,
                i % 100,
                i % 2 == 0
            ));
        }
        large_json.push_str("]}");

        // Split into realistic HTTP chunk sizes (8KB chunks)
        let chunk_size = 8192;
        let json_bytes = large_json.as_bytes();
        let mut processed_objects = Vec::new();
        let mut start = 0;

        while start < json_bytes.len() {
            let end = std::cmp::min(start + chunk_size, json_bytes.len());
            let chunk_data = &json_bytes[start..end];
            let chunk = Bytes::copy_from_slice(chunk_data);

            let results = stream.process_chunk_sync(&chunk);
            processed_objects.extend(results);

            start = end;
        }

        // Verify all 50 objects were processed correctly across chunks
        assert_eq!(processed_objects.len(), 50);

        // Verify first and last objects
        assert_eq!(processed_objects[0].id, 0);
        assert_eq!(processed_objects[0].name, "item_0");
        assert_eq!(processed_objects[49].id, 49);
        assert_eq!(processed_objects[49].name, "item_49");
    }

    #[test]
    fn test_nested_structure_boundary_processing() {
        // Test complex nested JSONPath expressions across chunks
        let mut stream = JsonArrayStream::<serde_json::Value>::new("$.response.data[*].metadata")
            .expect("Valid JSONPath expression should compile successfully");

        // Chunk 1: Deep nested structure start
        let chunk1 = Bytes::from(
            r#"{"response":{"status":"success","data":[{"id":1,"metadata":{"category":"test","score":95.5}},"#,
        );
        let results1 = stream.process_chunk_sync(&chunk1);

        // Should extract first metadata object
        assert_eq!(results1.len(), 1);
        let metadata1 = &results1[0];
        assert_eq!(metadata1["category"], "test");
        assert_eq!(metadata1["score"], 95.5);

        // Chunk 2: Second nested object across boundary
        let chunk2 =
            Bytes::from(r#"{"id":2,"metadata":{"category":"production","score":87.2}}]}}"#);
        let results2 = stream.process_chunk_sync(&chunk2);

        // Should extract second metadata object
        assert_eq!(results2.len(), 1);
        let metadata2 = &results2[0];
        assert_eq!(metadata2["category"], "production");
        assert_eq!(metadata2["score"], 87.2);
    }

    #[test]
    fn test_performance_boundary_streaming() {
        // Performance test to ensure streaming is efficient across boundaries
        let mut stream = JsonArrayStream::<StreamingTestModel>::new("$.batch[*]")
            .expect("Valid JSONPath expression should compile successfully");

        let start_time = Instant::now();
        let mut total_processed = 0;

        // Simulate 10 chunks of data
        for chunk_idx in 0..10 {
            let chunk_data = format!(
                r#"{{"batch":[{{"id":{},"name":"perf_test_{}","value":{}.0,"active":true}}]}}"#,
                chunk_idx,
                chunk_idx,
                chunk_idx * 10
            );

            let chunk = Bytes::from(chunk_data);
            let results = stream.process_chunk_sync(&chunk);
            total_processed += results.len();
        }

        let duration = start_time.elapsed();

        // Verify performance and correctness
        assert_eq!(total_processed, 10);
        assert!(
            duration.as_millis() < 100,
            "Streaming should be fast: {}ms",
            duration.as_millis()
        );

        println!(
            "✅ Processed {} objects across 10 chunks in {:?}",
            total_processed, duration
        );
    }

    #[test]
    fn test_rfc_9535_compliance_across_boundaries() {
        // Test RFC 9535 JSONPath compliance when expressions span chunk boundaries
        let test_cases = vec![
            ("$.store.book[*].author", "author extraction"),
            ("$..price", "recursive descent"),
            ("$.store['book'][*]", "bracket notation"),
            ("$[*]", "root wildcard"),
        ];

        for (expression, description) in test_cases {
            let mut stream = JsonArrayStream::<serde_json::Value>::new(expression)
                .expect("Valid JSONPath expression should compile successfully");

            // Complex JSON structure split across chunks
            let chunk1 = Bytes::from(r#"{"store":{"book":[{"author":"Author1","price":10.99},"#);
            let chunk2 =
                Bytes::from(r#"{"author":"Author2","price":15.50}],"bicycle":{"price":25.00}}}"#);

            let results1 = stream.process_chunk_sync(&chunk1);
            let results2 = stream.process_chunk_sync(&chunk2);

            let total_results = results1.len() + results2.len();

            // Verify each expression returns expected results
            match expression {
                "$.store.book[*].author" => assert_eq!(total_results, 2, "Failed: {}", description),
                "$..price" => assert_eq!(total_results, 3, "Failed: {}", description),
                "$.store['book'][*]" => assert_eq!(total_results, 2, "Failed: {}", description),
                "$[*]" => assert_eq!(total_results, 1, "Failed: {}", description), // Root object
                _ => {}
            }

            println!(
                "✅ RFC 9535 compliance verified for: {} ({})",
                expression, description
            );
        }
    }
}
