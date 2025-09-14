# Test HTTP Response Handling

## Task Description

Comprehensive testing of the fixed HTTP response header and body collection functionality to ensure no data loss and proper functionality.

## Test Categories

### 1. Header Collection Tests

**Create test file**: `packages/client/tests/response_header_tests.rs`

```rust
#[cfg(test)]
mod header_collection_tests {
    use super::*;

    #[tokio::test]
    async fn test_standard_headers_collection() {
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/json\r\n",
            "Content-Length: 1024\r\n", 
            "Cache-Control: max-age=3600\r\n",
            "X-Custom-Header: test-value\r\n",
            "\r\n"
        ], b"response body content");
        
        let result = response.collect_and_cache_headers();
        assert!(result.is_ok(), "Header collection should succeed");
        
        let headers = response.headers();
        assert_eq!(headers.len(), 4, "Should collect all headers");
        assert_eq!(headers.get("Content-Type").unwrap(), "application/json");
        assert_eq!(headers.get("Content-Length").unwrap(), "1024");
        assert_eq!(headers.get("Cache-Control").unwrap(), "max-age=3600");
        assert_eq!(headers.get("X-Custom-Header").unwrap(), "test-value");
    }

    #[tokio::test]
    async fn test_malformed_headers_handling() {
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Valid-Header: good-value\r\n",
            "Malformed-Header-No-Colon\r\n", // Invalid header
            "Another-Valid: header\r\n",
            "\r\n"
        ], b"body");
        
        let result = response.collect_and_cache_headers();
        assert!(result.is_ok(), "Should handle malformed headers gracefully");
        
        let headers = response.headers();
        assert_eq!(headers.get("Valid-Header").unwrap(), "good-value");
        assert_eq!(headers.get("Another-Valid").unwrap(), "header");
        // Malformed header should be skipped, not cause failure
    }

    #[tokio::test]
    async fn test_large_number_of_headers() {
        let mut header_lines = vec!["HTTP/1.1 200 OK\r\n".to_string()];
        
        // Create 100 custom headers
        for i in 0..100 {
            header_lines.push(format!("Custom-Header-{}: value-{}\r\n", i, i));
        }
        header_lines.push("\r\n".to_string());
        
        let header_strs: Vec<&str> = header_lines.iter().map(|s| s.as_str()).collect();
        let response = create_test_response(&header_strs, b"body");
        
        let result = response.collect_and_cache_headers();
        assert!(result.is_ok(), "Should handle many headers");
        
        let headers = response.headers();
        assert_eq!(headers.len(), 100, "Should collect all 100 headers");
        assert_eq!(headers.get("Custom-Header-50").unwrap(), "value-50");
        assert_eq!(headers.get("Custom-Header-99").unwrap(), "value-99");
    }
}
```

### 2. Body Collection Tests

```rust
#[cfg(test)]
mod body_collection_tests {
    use super::*;

    #[tokio::test]
    async fn test_json_body_collection() {
        let json_body = br#"{"message": "Hello World", "count": 42, "success": true}"#;
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/json\r\n",
            "Content-Length: 56\r\n",
            "\r\n"
        ], json_body);
        
        let collected_body = response.collect_body().unwrap();
        assert_eq!(collected_body, json_body);
        assert!(!collected_body.is_empty(), "Body should not be empty");
        
        // Test JSON parsing
        let parsed: serde_json::Value = response.json().unwrap();
        assert_eq!(parsed["message"], "Hello World");
        assert_eq!(parsed["count"], 42);
        assert_eq!(parsed["success"], true);
    }

    #[tokio::test]
    async fn test_binary_data_collection() {
        // Create binary test data (image-like data)
        let binary_data: Vec<u8> = (0..1024).map(|i| (i % 256) as u8).collect();
        
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/octet-stream\r\n",
            "Content-Length: 1024\r\n",
            "\r\n"
        ], &binary_data);
        
        let collected_body = response.collect_body().unwrap();
        assert_eq!(collected_body.len(), 1024);
        assert_eq!(collected_body, binary_data);
    }

    #[tokio::test]  
    async fn test_large_body_handling() {
        // Create 50MB test data
        let large_body = vec![42u8; 50_000_000];
        
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/octet-stream\r\n",
            "Content-Length: 50000000\r\n",
            "\r\n"
        ], &large_body);
        
        let result = response.collect_body();
        assert!(result.is_ok(), "Should handle large bodies within limit");
        
        let collected = result.unwrap();
        assert_eq!(collected.len(), 50_000_000);
    }

    #[tokio::test]
    async fn test_memory_limit_protection() {
        // Create body larger than 100MB limit
        let huge_body = vec![0u8; 150_000_000]; 
        
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Length: 150000000\r\n",
            "\r\n"
        ], &huge_body);
        
        let result = response.collect_body();
        assert!(result.is_err(), "Should reject bodies over memory limit");
        
        if let Err(ResponseError::MemoryLimit(size)) = result {
            assert!(size > 100_000_000, "Error should indicate size limit exceeded");
        } else {
            panic!("Expected MemoryLimit error");
        }
    }
}
```

### 3. Integration Tests

```rust
#[cfg(test)]
mod integration_tests {
    use super::*;

    #[tokio::test]
    async fn test_end_to_end_response_processing() {
        // Simulate complete HTTP response with headers and body
        let response = create_test_response(&[
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/json\r\n",
            "Content-Length: 85\r\n",
            "Cache-Control: public, max-age=300\r\n",
            "X-API-Version: 1.2.3\r\n",
            "\r\n"
        ], br#"{"users": [{"name": "Alice", "id": 1}, {"name": "Bob", "id": 2}], "count": 2}"#);
        
        // Test header collection
        response.collect_and_cache_headers().unwrap();
        let headers = response.headers();
        assert_eq!(headers.len(), 4);
        assert_eq!(headers.get("Content-Type").unwrap(), "application/json");
        
        // Test body collection  
        let body = response.collect_body().unwrap();
        assert!(!body.is_empty());
        
        // Test JSON parsing
        let parsed: serde_json::Value = response.json().unwrap();
        assert_eq!(parsed["count"], 2);
        assert_eq!(parsed["users"][0]["name"], "Alice");
        
        // Test caching (second access should be from cache)
        let cached_body = response.collect_body().unwrap();
        assert_eq!(body, cached_body);
    }

    #[tokio::test]
    async fn test_concurrent_response_processing() {
        let responses: Vec<_> = (0..100).map(|i| {
            let body = format!(r#"{{"id": {}, "message": "Response {}" }}"#, i, i);
            create_test_response(&[
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: application/json\r\n",
                &format!("Content-Length: {}\r\n", body.len()),
                "\r\n"
            ], body.as_bytes())
        }).collect();
        
        // Process all responses concurrently
        let handles: Vec<_> = responses.into_iter().map(|response| {
            tokio::spawn(async move {
                response.collect_and_cache_headers().unwrap();
                let body = response.collect_body().unwrap();
                let parsed: serde_json::Value = response.json().unwrap();
                parsed["id"].as_u64().unwrap()
            })
        }).collect();
        
        // Wait for all to complete
        let results: Vec<_> = futures::future::join_all(handles).await
            .into_iter().map(|r| r.unwrap()).collect();
        
        // Verify all responses processed correctly
        assert_eq!(results.len(), 100);
        for (i, &id) in results.iter().enumerate() {
            assert_eq!(id, i as u64);
        }
    }
}
```

### 4. Performance Tests

```rust
#[cfg(test)]
mod performance_tests {
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn test_header_collection_performance() {
        let start = Instant::now();
        
        // Create many responses with headers
        for _ in 0..1000 {
            let response = create_test_response(&[
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: application/json\r\n",
                "Cache-Control: max-age=3600\r\n",
                "X-Request-ID: 12345\r\n",
                "\r\n"
            ], b"test body");
            
            response.collect_and_cache_headers().unwrap();
            let headers = response.headers();
            assert_eq!(headers.len(), 3);
        }
        
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_secs(1), 
                "1000 header collections should complete in <1s, took {:?}", elapsed);
    }

    #[tokio::test]
    async fn test_body_collection_performance() {
        let start = Instant::now();
        let test_body = vec![42u8; 10_000]; // 10KB body
        
        // Process 1000 responses
        for _ in 0..1000 {
            let response = create_test_response(&[
                "HTTP/1.1 200 OK\r\n",
                "Content-Length: 10000\r\n",
                "\r\n"
            ], &test_body);
            
            let body = response.collect_body().unwrap();
            assert_eq!(body.len(), 10_000);
        }
        
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_secs(2),
                "1000 body collections should complete in <2s, took {:?}", elapsed);
    }
}
```

## Success Criteria

✅ **No data loss**: Headers and bodies correctly collected without missing data
✅ **Error handling**: Graceful handling of malformed headers and oversized bodies  
✅ **Memory safety**: Memory limits enforced for large responses
✅ **Performance**: Fast collection for typical response sizes
✅ **Concurrent safety**: Multiple responses can be processed simultaneously
✅ **Caching**: Subsequent access uses cached data
✅ **Type safety**: Proper error types and JSON parsing

## Dependencies

**Prerequisites**: 
- Task 0 (header collection fix)
- Task 1 (body collection fix)
- Task 2 (stream interface methods)

**Validates**: 
- Complete Milestone 1 functionality
- Readiness for Milestone 3 integration testing

## Test Execution Commands

```bash
# Run all response processing tests
cargo nextest run response_header_tests response_body_collection integration_tests --package quyc_client

# Run with memory profiling
valgrind cargo test test_memory_limit_protection --package quyc_client

# Performance benchmarking
cargo bench response_processing --package quyc_client

# Concurrent stress test
cargo test test_concurrent_response_processing --package quyc_client -- --nocapture
```

## File References

- **Test Location**: `packages/client/tests/response_*_tests.rs` (to be created)
- **Header Implementation**: [`packages/client/src/http/response/core.rs`](../packages/client/src/http/response/core.rs) 
- **Stream Interface**: [`packages/client/src/http/response/stream.rs`](../packages/client/src/http/response/stream.rs)
- **Existing Test Patterns**: [`tests/`](../tests/)