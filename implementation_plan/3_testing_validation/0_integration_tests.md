# Integration Tests for All Fixes

## Task Description

Comprehensive integration testing to validate that all fixes across Milestones 0, 1, and 2 work together correctly in realistic scenarios that mirror production usage.

## Test Categories

### 1. End-to-End HTTP/3 Streaming Tests

**Create test file**: `packages/client/tests/integration_http3_streaming.rs`

```rust
#[cfg(test)]
mod http3_integration_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn test_complete_http3_request_response_cycle() {
        // Test the complete flow: connection -> request -> response -> processing
        let client = HttpClient::new().unwrap();
        
        // Create mock HTTP/3 server response
        let mock_response_data = serde_json::json!({
            "users": [
                {"id": 1, "name": "Alice", "role": "admin"},
                {"id": 2, "name": "Bob", "role": "user"},
                {"id": 3, "name": "Charlie", "role": "user"}
            ],
            "total": 3,
            "page": 1
        });
        
        let mock_server = start_mock_http3_server(8080, mock_response_data).await;
        
        let start = Instant::now();
        
        // This should use non-blocking HTTP/3 connection (Milestone 0)
        let response = client
            .get("https://localhost:8080/api/users")
            .header("Accept", "application/json")
            .send()
            .await
            .unwrap();
        
        let connection_time = start.elapsed();
        
        // Connection should be non-blocking and fast
        assert!(connection_time < Duration::from_secs(5), 
                "HTTP/3 connection took {:?}, expected <5s", connection_time);
        
        // Test header collection (Milestone 1)
        response.collect_and_cache_headers().unwrap();
        let headers = response.headers();
        assert!(!headers.is_empty(), "Headers should be collected");
        assert!(headers.contains_key("content-type"));
        
        // Test body collection (Milestone 1)  
        let body_data = response.collect_body().unwrap();
        assert!(!body_data.is_empty(), "Body should be collected");
        
        // Test JSON parsing
        let json_response: serde_json::Value = response.json().unwrap();
        assert_eq!(json_response["total"], 3);
        
        // Test JSONPath processing (Milestone 2)
        let name_expression = compile_jsonpath("$.users[*].name").unwrap();
        let config = TimeoutConfig::for_jsonpath();
        let names = evaluate_jsonpath_with_timeout(&name_expression, &json_response, &config)
            .await
            .unwrap();
        
        // Verify JSONPath extraction works
        match names {
            serde_json::Value::Array(arr) => assert_eq!(arr.len(), 3),
            _ => panic!("Expected array of names"),
        }
        
        mock_server.shutdown().await;
    }

    #[tokio::test]
    async fn test_streaming_response_with_jsonpath() {
        let client = HttpClient::new().unwrap();
        
        // Large streaming response
        let large_data: Vec<serde_json::Value> = (0..1000).map(|i| {
            serde_json::json!({
                "id": i,
                "timestamp": format!("2024-01-01T{:02}:00:00Z", i % 24),
                "value": i * 1.5,
                "active": i % 2 == 0
            })
        }).collect();
        
        let streaming_response = serde_json::json!({
            "data": large_data,
            "metadata": {"count": 1000}
        });
        
        let mock_server = start_streaming_mock_server(8081, streaming_response).await;
        
        // Test streaming with JSONPath processing
        let stream = client
            .get("https://localhost:8081/api/stream")
            .send_stream()
            .await
            .unwrap();
        
        // Process stream with JSONPath (should be non-blocking)
        let processor = JsonStreamProcessor::<serde_json::Value>::new("$.data[*].id");
        
        let start = Instant::now();
        let ids: Vec<serde_json::Value> = stream
            .map(|chunk| processor.process_chunk(chunk))
            .collect::<Result<Vec<_>, _>>()
            .await
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        let processing_time = start.elapsed();
        
        // Should process all 1000 items
        assert_eq!(ids.len(), 1000);
        
        // Processing should be efficient (non-blocking)
        assert!(processing_time < Duration::from_secs(10),
                "Stream processing took {:?}, expected <10s", processing_time);
        
        mock_server.shutdown().await;
    }

    #[tokio::test]
    async fn test_concurrent_requests_no_blocking() {
        let client = HttpClient::new().unwrap();
        
        // Setup multiple mock servers
        let servers = start_multiple_mock_servers(5, 8100).await;
        
        let start = Instant::now();
        
        // Make 50 concurrent requests (10 per server)
        let handles: Vec<_> = (0..50).map(|i| {
            let client_clone = client.clone();
            let port = 8100 + (i % 5);
            
            tokio::spawn(async move {
                let response = client_clone
                    .get(&format!("https://localhost:{}/api/test", port))
                    .send()
                    .await
                    .unwrap();
                
                // Process response completely
                response.collect_and_cache_headers().unwrap();
                let body = response.collect_body().unwrap();
                
                // Return request number for verification
                i
            })
        }).collect();
        
        let results: Vec<_> = futures::future::join_all(handles).await;
        let total_time = start.elapsed();
        
        // All requests should succeed
        assert_eq!(results.len(), 50);
        assert!(results.iter().all(|r| r.is_ok()));
        
        // Should complete quickly with non-blocking connections
        assert!(total_time < Duration::from_secs(30),
                "50 concurrent requests took {:?}, expected <30s", total_time);
        
        for server in servers {
            server.shutdown().await;
        }
    }
}
```

### 2. HTTP/2 Fallback Integration Tests

```rust
#[cfg(test)]
mod http2_fallback_tests {
    use super::*;

    #[tokio::test]
    async fn test_http3_to_http2_fallback() {
        let client = HttpClient::new().unwrap();
        
        // Mock server that doesn't support HTTP/3
        let http2_server = start_mock_http2_only_server(8090).await;
        
        let start = Instant::now();
        
        // Client should attempt HTTP/3, then fallback to HTTP/2
        let response = client
            .get("https://localhost:8090/api/fallback-test")
            .send()
            .await
            .unwrap();
        
        let fallback_time = start.elapsed();
        
        // Should fallback quickly without blocking
        assert!(fallback_time < Duration::from_secs(10),
                "HTTP/2 fallback took {:?}, expected <10s", fallback_time);
        
        // Response processing should work the same
        response.collect_and_cache_headers().unwrap();
        let headers = response.headers();
        assert!(headers.contains_key("content-type"));
        
        let body = response.collect_body().unwrap();
        assert!(!body.is_empty());
        
        http2_server.shutdown().await;
    }

    #[tokio::test]
    async fn test_mixed_protocol_concurrent_requests() {
        let client = HttpClient::new().unwrap();
        
        // Some servers support HTTP/3, others only HTTP/2
        let http3_server = start_mock_http3_server(8091, serde_json::json!({"type": "http3"})).await;
        let http2_server = start_mock_http2_only_server(8092).await;
        
        let requests = vec![
            ("https://localhost:8091/api/data", "http3"),
            ("https://localhost:8092/api/data", "http2"),
            ("https://localhost:8091/api/data", "http3"),
            ("https://localhost:8092/api/data", "http2"),
        ];
        
        let handles: Vec<_> = requests.into_iter().map(|(url, expected_type)| {
            let client_clone = client.clone();
            let url = url.to_string();
            let expected = expected_type.to_string();
            
            tokio::spawn(async move {
                let response = client_clone
                    .get(&url)
                    .send()
                    .await
                    .unwrap();
                
                response.collect_and_cache_headers().unwrap();
                let body = response.collect_body().unwrap();
                let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
                
                (expected, json["type"].as_str().unwrap().to_string())
            })
        }).collect();
        
        let results: Vec<_> = futures::future::join_all(handles).await;
        
        // All should succeed with correct protocol detection
        for result in results {
            let (expected, actual) = result.unwrap();
            assert_eq!(expected, actual);
        }
        
        http3_server.shutdown().await;
        http2_server.shutdown().await;
    }
}
```

### 3. Complete Data Processing Pipeline Tests

```rust
#[cfg(test)]
mod data_pipeline_tests {
    use super::*;

    #[tokio::test]
    async fn test_ai_api_streaming_simulation() {
        // Simulate OpenAI-style streaming API response
        let client = HttpClient::new().unwrap();
        
        let streaming_chunks = vec![
            r#"data: {"id":"1","object":"chat.completion.chunk","choices":[{"delta":{"content":"Hello"}}]}"#,
            r#"data: {"id":"1","object":"chat.completion.chunk","choices":[{"delta":{"content":" world"}}]}"#,
            r#"data: {"id":"1","object":"chat.completion.chunk","choices":[{"delta":{"content":"!"}}]}"#,
            r#"data: [DONE]"#,
        ];
        
        let mock_ai_server = start_mock_sse_server(8093, streaming_chunks).await;
        
        let stream = client
            .post("https://localhost:8093/v1/chat/completions")
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({
                "model": "gpt-4",
                "messages": [{"role": "user", "content": "Hello"}],
                "stream": true
            }))
            .unwrap()
            .send_stream()
            .await
            .unwrap();
        
        // Process SSE stream with JSONPath extraction
        let mut content_parts = Vec::new();
        let mut sse_stream = stream.sse();
        
        while let Some(event) = sse_stream.next().await {
            match event {
                Ok(event) => {
                    if event.data() == "[DONE]" {
                        break;
                    }
                    
                    // Parse JSON and extract content using JSONPath
                    let json: serde_json::Value = serde_json::from_str(event.data()).unwrap();
                    let content_expr = compile_jsonpath("$.choices[0].delta.content").unwrap();
                    let config = TimeoutConfig::for_realtime();
                    
                    if let Ok(content) = evaluate_jsonpath_with_timeout(&content_expr, &json, &config).await {
                        if let serde_json::Value::String(text) = content {
                            content_parts.push(text);
                        }
                    }
                }
                Err(e) => panic!("SSE stream error: {}", e),
            }
        }
        
        let complete_response = content_parts.join("");
        assert_eq!(complete_response, "Hello world!");
        
        mock_ai_server.shutdown().await;
    }

    #[tokio::test]
    async fn test_large_json_processing_pipeline() {
        let client = HttpClient::new().unwrap();
        
        // Large JSON response (simulating data analytics API)
        let analytics_data = serde_json::json!({
            "summary": {
                "total_users": 50000,
                "active_users": 35000,
                "conversion_rate": 0.12
            },
            "user_segments": (0..1000).map(|i| serde_json::json!({
                "segment_id": i,
                "name": format!("Segment {}", i),
                "user_count": 50 + i,
                "metrics": {
                    "avg_session_duration": 120 + i,
                    "bounce_rate": 0.2 + (i as f64 * 0.001),
                    "conversion_events": i * 2
                }
            })).collect::<Vec<_>>(),
            "time_series": (0..365).map(|day| serde_json::json!({
                "date": format!("2024-{:02}-{:02}", (day / 30) + 1, (day % 30) + 1),
                "daily_active_users": 1000 + (day * 10),
                "revenue": (day as f64) * 12.5
            })).collect::<Vec<_>>()
        });
        
        let mock_analytics_server = start_mock_server(8094, analytics_data).await;
        
        let start = Instant::now();
        
        // Fetch large response
        let response = client
            .get("https://localhost:8094/api/analytics")
            .send()
            .await
            .unwrap();
        
        // Test all components working together
        response.collect_and_cache_headers().unwrap();
        let body = response.collect_body().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        
        // Extract different data points using JSONPath
        let config = TimeoutConfig::for_large_data();
        
        let total_users_expr = compile_jsonpath("$.summary.total_users").unwrap();
        let total_users = evaluate_jsonpath_with_timeout(&total_users_expr, &json, &config)
            .await
            .unwrap();
        assert_eq!(total_users, serde_json::Value::Number(serde_json::Number::from(50000)));
        
        let segment_names_expr = compile_jsonpath("$.user_segments[0:5].name").unwrap();
        let segment_names = evaluate_jsonpath_with_timeout(&segment_names_expr, &json, &config)
            .await
            .unwrap();
        
        match segment_names {
            serde_json::Value::Array(names) => assert_eq!(names.len(), 5),
            _ => panic!("Expected array of segment names"),
        }
        
        let revenue_data_expr = compile_jsonpath("$.time_series[*].revenue").unwrap();
        let revenues = evaluate_jsonpath_with_timeout(&revenue_data_expr, &json, &config)
            .await
            .unwrap();
        
        match revenues {
            serde_json::Value::Array(values) => assert_eq!(values.len(), 365),
            _ => panic!("Expected array of revenue values"),
        }
        
        let processing_time = start.elapsed();
        
        // Should handle large data efficiently
        assert!(processing_time < Duration::from_secs(30),
                "Large JSON processing took {:?}, expected <30s", processing_time);
        
        mock_analytics_server.shutdown().await;
    }
}
```

### 4. Error Recovery Integration Tests

```rust
#[cfg(test)]
mod error_recovery_tests {
    use super::*;

    #[tokio::test]
    async fn test_connection_failure_recovery() {
        let client = HttpClient::new().unwrap();
        
        // Server that fails initially then succeeds
        let flaky_server = start_flaky_mock_server(8095, 3).await; // Fail first 3 requests
        
        let mut attempts = 0;
        let mut last_error = None;
        
        // Retry loop (simulating application-level retry)
        loop {
            attempts += 1;
            
            match client.get("https://localhost:8095/api/flaky").send().await {
                Ok(response) => {
                    // Should eventually succeed
                    response.collect_and_cache_headers().unwrap();
                    let body = response.collect_body().unwrap();
                    assert!(!body.is_empty());
                    break;
                }
                Err(e) => {
                    last_error = Some(e);
                    if attempts > 5 {
                        panic!("Still failing after 5 attempts: {:?}", last_error);
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
        
        // Should have recovered after a few attempts
        assert!(attempts <= 4, "Should recover within 4 attempts, took {}", attempts);
        
        flaky_server.shutdown().await;
    }

    #[tokio::test]
    async fn test_malformed_response_handling() {
        let client = HttpClient::new().unwrap();
        
        // Server that returns malformed responses
        let malformed_responses = vec![
            "Invalid JSON: {broken", // Malformed JSON
            "", // Empty response
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\ndata", // Incorrect content length
        ];
        
        let malformed_server = start_mock_server_with_responses(8096, malformed_responses).await;
        
        for i in 0..3 {
            let response = client
                .get(&format!("https://localhost:8096/api/malformed/{}", i))
                .send()
                .await;
            
            match response {
                Ok(resp) => {
                    // Even with malformed data, basic operations should not panic
                    let header_result = resp.collect_and_cache_headers();
                    let body_result = resp.collect_body();
                    
                    // Operations may fail, but should fail gracefully
                    if let Ok(body) = body_result {
                        // If body collection succeeds, try JSON parsing
                        let json_result = serde_json::from_slice::<serde_json::Value>(&body);
                        // This may fail, but shouldn't panic
                    }
                }
                Err(e) => {
                    // Network errors are acceptable
                    log::info!("Expected error for malformed response: {}", e);
                }
            }
        }
        
        malformed_server.shutdown().await;
    }
}
```

## Success Criteria

✅ **Full pipeline integration**: HTTP connection → response processing → JSONPath extraction works end-to-end
✅ **No blocking operations**: All async operations remain non-blocking under load
✅ **Protocol fallback**: HTTP/3 to HTTP/2 fallback works seamlessly  
✅ **Streaming performance**: Large data processing completes efficiently
✅ **Concurrent handling**: Multiple simultaneous requests work correctly
✅ **Error resilience**: System recovers gracefully from various failure modes
✅ **Real-world scenarios**: AI API and analytics use cases work correctly

## Dependencies

**Prerequisites**: 
- Milestone 0 (HTTP protocol infrastructure)
- Milestone 1 (HTTP response processing)
- Milestone 2 (JSONPath processing)

**Validates**: 
- All fixes work together correctly
- System ready for production use

## Test Execution Commands

```bash
# Run all integration tests
cargo nextest run integration --package quyc_client

# Run with stress testing
cargo test integration_tests --package quyc_client --release -- --nocapture

# Test with actual network (if mock servers support it)
cargo test integration_tests --package quyc_client --features="network-tests"

# Performance integration testing
cargo bench integration_performance --package quyc_client

# Memory leak detection
valgrind cargo test integration_tests --package quyc_client
```

## File References

- **Test Location**: `packages/client/tests/integration_*.rs` (to be created)
- **Mock Servers**: `packages/client/tests/helpers/mock_servers.rs` (to be created)  
- **HTTP Protocol Fixes**: Milestone 0 implementations
- **Response Processing Fixes**: Milestone 1 implementations
- **JSONPath Processing Fixes**: Milestone 2 implementations