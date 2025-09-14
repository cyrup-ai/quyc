# Test JSONPath Expression Processing

## Task Description

Comprehensive testing of the fixed JSONPath processing functionality including evaluator, child selectors, and timeout handling to ensure correct behavior and performance.

## Test Categories

### 1. Basic JSONPath Expression Tests

**Create test file**: `packages/client/tests/jsonpath_basic_tests.rs`

```rust
#[cfg(test)]
mod basic_jsonpath_tests {
    use super::*;

    #[tokio::test]
    async fn test_root_selector() {
        let json = serde_json::json!({
            "name": "Alice",
            "age": 30
        });
        
        let expression = compile_jsonpath("$").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        assert_eq!(result, json);
    }

    #[tokio::test]
    async fn test_property_selector() {
        let json = serde_json::json!({
            "user": {
                "name": "Alice",
                "age": 30,
                "email": "alice@example.com"
            }
        });
        
        let expression = compile_jsonpath("$.user.name").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        assert_eq!(result, serde_json::Value::String("Alice".to_string()));
    }

    #[tokio::test]
    async fn test_array_index_selector() {
        let json = serde_json::json!({
            "users": [
                {"name": "Alice", "id": 1},
                {"name": "Bob", "id": 2},
                {"name": "Charlie", "id": 3}
            ]
        });
        
        let expression = compile_jsonpath("$.users[1]").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        let expected = serde_json::json!({"name": "Bob", "id": 2});
        assert_eq!(result, expected);
    }

    #[tokio::test]
    async fn test_wildcard_selector() {
        let json = serde_json::json!({
            "user1": {"name": "Alice"},
            "user2": {"name": "Bob"},
            "user3": {"name": "Charlie"}
        });
        
        let expression = compile_jsonpath("$.*.name").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        assert_eq!(results.len(), 3);
        let names: Vec<String> = results.into_iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        
        assert!(names.contains(&"Alice".to_string()));
        assert!(names.contains(&"Bob".to_string()));
        assert!(names.contains(&"Charlie".to_string()));
    }

    #[tokio::test]
    async fn test_array_wildcard() {
        let json = serde_json::json!({
            "items": [10, 20, 30, 40, 50]
        });
        
        let expression = compile_jsonpath("$.items[*]").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        assert_eq!(results.len(), 5);
        let values: Vec<i64> = results.into_iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        
        assert_eq!(values, vec![10, 20, 30, 40, 50]);
    }
}
```

### 2. Complex JSONPath Expression Tests

```rust
#[cfg(test)]
mod complex_jsonpath_tests {
    use super::*;

    #[tokio::test]
    async fn test_nested_property_navigation() {
        let json = serde_json::json!({
            "company": {
                "departments": {
                    "engineering": {
                        "teams": {
                            "backend": {
                                "lead": "Alice",
                                "members": ["Bob", "Charlie"]
                            }
                        }
                    }
                }
            }
        });
        
        let expression = compile_jsonpath("$.company.departments.engineering.teams.backend.lead").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        assert_eq!(result, serde_json::Value::String("Alice".to_string()));
    }

    #[tokio::test]
    async fn test_mixed_selectors() {
        let json = serde_json::json!({
            "data": [
                {"users": [{"name": "Alice", "active": true}, {"name": "Bob", "active": false}]},
                {"users": [{"name": "Charlie", "active": true}]},
                {"users": []}
            ]
        });
        
        let expression = compile_jsonpath("$.data[*].users[*].name").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        assert_eq!(results.len(), 3);
        let names: Vec<String> = results.into_iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        
        assert!(names.contains(&"Alice".to_string()));
        assert!(names.contains(&"Bob".to_string()));
        assert!(names.contains(&"Charlie".to_string()));
    }

    #[tokio::test]
    async fn test_recursive_descent() {
        let json = serde_json::json!({
            "level1": {
                "name": "L1",
                "level2": {
                    "name": "L2",
                    "level3": {
                        "name": "L3",
                        "target": "found"
                    }
                }
            }
        });
        
        let expression = compile_jsonpath("$..target").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await.unwrap();
        
        assert_eq!(result, serde_json::Value::String("found".to_string()));
    }

    #[tokio::test]
    async fn test_array_slice_selector() {
        let json = serde_json::json!({
            "numbers": [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
        });
        
        let expression = compile_jsonpath("$.numbers[2:5]").unwrap();
        let results = evaluate_jsonpath_multi(&expression, &json).await.unwrap();
        
        assert_eq!(results.len(), 3);
        let values: Vec<i64> = results.into_iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        
        assert_eq!(values, vec![2, 3, 4]);
    }
}
```

### 3. Error Handling Tests

```rust
#[cfg(test)]
mod error_handling_tests {
    use super::*;

    #[tokio::test]
    async fn test_missing_property_error() {
        let json = serde_json::json!({
            "user": {"name": "Alice"}
        });
        
        let expression = compile_jsonpath("$.user.missing_property").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await;
        
        assert!(matches!(result, Err(JsonPathError::PropertyNotFound(_))));
    }

    #[tokio::test]
    async fn test_array_index_out_of_bounds() {
        let json = serde_json::json!({
            "items": ["a", "b", "c"]
        });
        
        let expression = compile_jsonpath("$.items[10]").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await;
        
        assert!(matches!(result, Err(JsonPathError::IndexOutOfBounds(10, 3))));
    }

    #[tokio::test]
    async fn test_invalid_context_navigation() {
        let json = serde_json::json!({
            "value": 42
        });
        
        // Try to navigate to property on a number value
        let expression = compile_jsonpath("$.value.property").unwrap();
        let result = evaluate_jsonpath(&expression, &json).await;
        
        assert!(matches!(result, Err(JsonPathError::InvalidContext(_))));
    }

    #[tokio::test]
    async fn test_malformed_expression() {
        let json = serde_json::json!({"test": "value"});
        
        // Invalid JSONPath syntax
        let result = compile_jsonpath("$.[invalid syntax");
        
        assert!(matches!(result, Err(JsonPathError::ParseError(_))));
    }
}
```

### 4. Performance and Timeout Tests

```rust
#[cfg(test)]
mod performance_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn test_large_json_processing() {
        // Create large JSON structure
        let mut users = Vec::new();
        for i in 0..10000 {
            users.push(serde_json::json!({
                "id": i,
                "name": format!("User{}", i),
                "email": format!("user{}@example.com", i),
                "active": i % 2 == 0
            }));
        }
        
        let json = serde_json::json!({"users": users});
        
        let expression = compile_jsonpath("$.users[*].name").unwrap();
        let config = TimeoutConfig::for_large_data();
        
        let start = Instant::now();
        let results = evaluate_jsonpath_with_timeout(&expression, &json, &config).await.unwrap();
        let elapsed = start.elapsed();
        
        // Should complete within reasonable time
        assert!(elapsed < Duration::from_secs(30));
        
        // Should extract all names (as a JSON array or individual results)
        match results {
            serde_json::Value::Array(arr) => assert_eq!(arr.len(), 10000),
            _ => panic!("Expected array result for wildcard selector"),
        }
    }

    #[tokio::test]
    async fn test_timeout_enforcement() {
        // Create deeply nested structure that would take time to process
        let mut current = serde_json::json!({"target": "found"});
        for i in 0..1000 {
            current = serde_json::json!({
                format!("level{}", i): current
            });
        }
        
        let expression = compile_jsonpath("$..target").unwrap();
        let config = TimeoutConfig {
            total_timeout: Duration::from_millis(100), // Very short timeout
            step_timeout: None,
            log_timeouts: true,
            progress_interval: Duration::from_millis(10),
            enable_yielding: true,
            yield_interval: 10,
        };
        
        let start = Instant::now();
        let result = evaluate_jsonpath_with_timeout(&expression, &current, &config).await;
        let elapsed = start.elapsed();
        
        // Should timeout quickly
        assert!(matches!(result, Err(JsonPathError::Timeout(_))));
        assert!(elapsed < Duration::from_millis(200));
    }

    #[tokio::test]
    async fn test_concurrent_evaluations() {
        let json = serde_json::json!({
            "data": (0..1000).map(|i| serde_json::json!({
                "id": i,
                "value": i * 2
            })).collect::<Vec<_>>()
        });
        
        let expressions = vec![
            compile_jsonpath("$.data[*].id").unwrap(),
            compile_jsonpath("$.data[*].value").unwrap(),
            compile_jsonpath("$.data[100:200]").unwrap(),
            compile_jsonpath("$.data[*].id").unwrap(),
            compile_jsonpath("$.data[*].value").unwrap(),
        ];
        
        let config = TimeoutConfig::for_jsonpath();
        
        let handles: Vec<_> = expressions.into_iter().map(|expr| {
            let json_clone = json.clone();
            let config_clone = config.clone();
            
            tokio::spawn(async move {
                evaluate_jsonpath_with_timeout(&expr, &json_clone, &config_clone).await
            })
        }).collect();
        
        let start = Instant::now();
        let results: Vec<_> = futures::future::join_all(handles).await;
        let elapsed = start.elapsed();
        
        // All should succeed
        assert!(results.iter().all(|r| r.is_ok()));
        
        // Should complete in reasonable time with concurrency
        assert!(elapsed < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn test_memory_efficiency() {
        // Create large JSON but only extract small portion
        let large_json = serde_json::json!({
            "metadata": {
                "version": "1.0",
                "created": "2024-01-01"
            },
            "data": (0..50000).map(|i| serde_json::json!({
                "id": i,
                "bulk_data": "x".repeat(1000) // Large string
            })).collect::<Vec<_>>()
        });
        
        // Only extract metadata (small portion)
        let expression = compile_jsonpath("$.metadata").unwrap();
        let config = TimeoutConfig::for_jsonpath();
        
        let result = evaluate_jsonpath_with_timeout(&expression, &large_json, &config).await.unwrap();
        
        let expected = serde_json::json!({
            "version": "1.0", 
            "created": "2024-01-01"
        });
        
        assert_eq!(result, expected);
        
        // Should complete quickly despite large input
        // (This tests that we don't process the entire data unnecessarily)
    }
}
```

### 5. Integration Tests with HTTP Responses

```rust
#[cfg(test)]
mod integration_tests {
    use super::*;

    #[tokio::test]
    async fn test_streaming_jsonpath_with_http_chunks() {
        // Simulate streaming JSON response 
        let json_data = serde_json::json!({
            "users": [
                {"name": "Alice", "role": "admin"},
                {"name": "Bob", "role": "user"},
                {"name": "Charlie", "role": "user"}
            ]
        });
        
        let json_bytes = serde_json::to_vec(&json_data).unwrap();
        
        // Create HTTP chunks (simulating streaming response)
        let chunks = vec![
            HttpChunk::Headers(b"Content-Type: application/json\r\n".to_vec()),
            HttpChunk::HeadersEnd,
            HttpChunk::Data(json_bytes[0..50].to_vec()),
            HttpChunk::Data(json_bytes[50..100].to_vec()),
            HttpChunk::Data(json_bytes[100..].to_vec()),
            HttpChunk::End,
        ];
        
        // Process using stream processor
        let processor = JsonStreamProcessor::<serde_json::Value>::new("$.users[*].name");
        let results = processor.process_chunks(chunks.into_iter()).collect::<Vec<_>>();
        
        assert_eq!(results.len(), 3);
        let names: Vec<String> = results.into_iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        
        assert!(names.contains(&"Alice".to_string()));
        assert!(names.contains(&"Bob".to_string()));
        assert!(names.contains(&"Charlie".to_string()));
    }

    #[tokio::test]
    async fn test_jsonpath_with_response_caching() {
        let json_response = serde_json::json!({
            "api_version": "2.0",
            "results": [
                {"id": 1, "title": "First Result"},
                {"id": 2, "title": "Second Result"}
            ]
        });
        
        // Simulate cached response processing
        let response = create_cached_http_response(json_response);
        
        // Extract API version using JSONPath
        let version_expr = compile_jsonpath("$.api_version").unwrap();
        let version_result = response.json_path(&version_expr).await.unwrap();
        
        assert_eq!(version_result, serde_json::Value::String("2.0".to_string()));
        
        // Extract result titles
        let titles_expr = compile_jsonpath("$.results[*].title").unwrap();
        let titles_results = response.json_path_multi(&titles_expr).await.unwrap();
        
        assert_eq!(titles_results.len(), 2);
        let titles: Vec<String> = titles_results.into_iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        
        assert!(titles.contains(&"First Result".to_string()));
        assert!(titles.contains(&"Second Result".to_string()));
    }
}
```

### 6. Stress Tests

```rust
#[cfg(test)]
mod stress_tests {
    use super::*;

    #[tokio::test]
    async fn test_deeply_nested_navigation() {
        // Create very deep nesting
        let mut current = serde_json::json!({"value": 42});
        for i in 0..100 {
            current = serde_json::json!({
                format!("level{}", i): current
            });
        }
        
        // Navigate through all levels
        let mut path = "$.level0".to_string();
        for i in 1..100 {
            path.push_str(&format!(".level{}", i));
        }
        path.push_str(".value");
        
        let expression = compile_jsonpath(&path).unwrap();
        let config = TimeoutConfig::for_jsonpath();
        
        let result = evaluate_jsonpath_with_timeout(&expression, &current, &config).await.unwrap();
        assert_eq!(result, serde_json::Value::Number(serde_json::Number::from(42)));
    }

    #[tokio::test]
    async fn test_wide_object_navigation() {
        // Create object with many properties
        let mut obj = serde_json::Map::new();
        for i in 0..10000 {
            obj.insert(format!("prop{}", i), serde_json::json!(format!("value{}", i)));
        }
        obj.insert("target".to_string(), serde_json::json!("found"));
        
        let json = serde_json::Value::Object(obj);
        
        let expression = compile_jsonpath("$.target").unwrap();
        let config = TimeoutConfig::for_large_data();
        
        let start = Instant::now();
        let result = evaluate_jsonpath_with_timeout(&expression, &json, &config).await.unwrap();
        let elapsed = start.elapsed();
        
        assert_eq!(result, serde_json::Value::String("found".to_string()));
        assert!(elapsed < Duration::from_secs(5)); // Should be fast for direct property access
    }
}
```

## Success Criteria

✅ **Basic functionality**: All simple JSONPath expressions work correctly
✅ **Complex navigation**: Nested and mixed selectors function properly
✅ **Error handling**: Graceful failure with appropriate error types
✅ **Performance**: Large data processing completes within reasonable time
✅ **Timeout enforcement**: Operations respect timeout configurations
✅ **Memory efficiency**: No excessive memory usage during processing
✅ **Concurrent safety**: Multiple evaluations work simultaneously
✅ **Integration**: Works correctly with HTTP response streaming

## Dependencies

**Prerequisites**: 
- Task 0 (evaluator blocking fix)
- Task 1 (child selector fix)
- Task 2 (timeout handling)

**Validates**: 
- Complete Milestone 2 functionality
- Readiness for production JSONPath processing

## Test Execution Commands

```bash
# Run all JSONPath tests
cargo nextest run jsonpath --package quyc_client

# Run with different timeout configurations
cargo test test_timeout_enforcement --package quyc_client -- --nocapture

# Stress testing
cargo test stress_tests --package quyc_client --release -- --nocapture

# Performance benchmarking
cargo bench jsonpath_performance --package quyc_client

# Memory profiling
valgrind cargo test test_memory_efficiency --package quyc_client

# Concurrent stress testing
cargo test test_concurrent_evaluations --package quyc_client -- --test-threads=1
```

## File References

- **Test Location**: `packages/client/tests/jsonpath_*_tests.rs` (to be created)
- **Evaluator**: [`packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs`](../packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs)
- **Child Selector**: [`packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs`](../packages/client/src/jsonpath/state_machine/engine/jsonpath_processing.rs)
- **Stream Processor**: [`packages/client/src/jsonpath/stream_processor/core.rs`](../packages/client/src/jsonpath/stream_processor/core.rs)
- **Timeout Handling**: `packages/client/src/jsonpath/timeout/` (new modules)