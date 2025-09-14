# Load Tests for Concurrent Operations

## Task Description

Load testing to verify that all fixes handle high-throughput, concurrent scenarios without runtime blocking, thread pool exhaustion, or performance degradation.

## Load Test Categories

### 1. High-Concurrency Connection Tests

**Create test file**: `packages/client/tests/load_connection_tests.rs`

```rust
#[tokio::test]
async fn test_1000_concurrent_http3_connections() {
    let client = HttpClient::new().unwrap();
    let mock_servers = start_multiple_mock_servers(10, 8200).await; // 10 servers
    
    let start = Instant::now();
    
    // 1000 concurrent connections (100 per server)
    let handles: Vec<_> = (0..1000).map(|i| {
        let client_clone = client.clone();
        let port = 8200 + (i % 10);
        
        tokio::spawn(async move {
            let response = client_clone
                .get(&format!("https://localhost:{}/load-test", port))
                .timeout_seconds(30)
                .send()
                .await?;
            
            response.collect_and_cache_headers()?;
            let body = response.collect_body()?;
            
            Ok::<_, Box<dyn std::error::Error>>(body.len())
        })
    }).collect();
    
    let results: Vec<_> = futures::future::join_all(handles).await;
    let total_time = start.elapsed();
    
    // All should succeed
    let success_count = results.iter().filter(|r| r.is_ok()).count();
    assert!(success_count >= 950, "At least 95% should succeed, got {}", success_count);
    
    // Should complete without blocking
    assert!(total_time < Duration::from_secs(60), 
            "1000 connections took {:?}, expected <60s", total_time);
    
    cleanup_servers(mock_servers).await;
}

#[tokio::test]
async fn test_sustained_high_throughput() {
    let client = HttpClient::new().unwrap();
    let server = start_high_throughput_mock_server(8300).await;
    
    let duration = Duration::from_secs(30); // 30-second sustained load
    let start = Instant::now();
    let mut request_count = 0;
    
    // Send requests as fast as possible for 30 seconds
    while start.elapsed() < duration {
        let batch_handles: Vec<_> = (0..20).map(|_| {
            let client_clone = client.clone();
            tokio::spawn(async move {
                client_clone
                    .get("https://localhost:8300/throughput-test")
                    .send()
                    .await
            })
        }).collect();
        
        let batch_results = futures::future::join_all(batch_handles).await;
        let batch_success = batch_results.iter().filter(|r| r.is_ok()).count();
        
        request_count += batch_success;
        
        // Brief pause to prevent overwhelming
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    
    let requests_per_second = request_count as f64 / duration.as_secs_f64();
    
    // Should handle significant throughput
    assert!(requests_per_second > 100.0, 
            "Throughput was {:.1} req/s, expected >100 req/s", requests_per_second);
    
    server.shutdown().await;
}
```

### 2. Memory Pressure Tests

```rust
#[tokio::test]
async fn test_memory_usage_under_load() {
    let client = HttpClient::new().unwrap();
    let server = start_mock_server_with_large_responses(8301).await;
    
    let initial_memory = get_memory_usage();
    
    // Process 100 large responses concurrently
    let handles: Vec<_> = (0..100).map(|i| {
        let client_clone = client.clone();
        
        tokio::spawn(async move {
            let response = client_clone
                .get(&format!("https://localhost:8301/large-data/{}", i))
                .send()
                .await?;
            
            response.collect_and_cache_headers()?;
            let body = response.collect_body()?; // Each ~1MB response
            
            // Process with JSONPath
            let json: serde_json::Value = serde_json::from_slice(&body)?;
            let expr = compile_jsonpath("$.data[*].id")?;
            let config = TimeoutConfig::for_large_data();
            let _result = evaluate_jsonpath_with_timeout(&expr, &json, &config).await?;
            
            Ok::<_, Box<dyn std::error::Error>>(body.len())
        })
    }).collect();
    
    let results: Vec<_> = futures::future::join_all(handles).await;
    let peak_memory = get_memory_usage();
    
    // All should succeed
    let success_count = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(success_count, 100, "All requests should succeed");
    
    let memory_increase = peak_memory - initial_memory;
    
    // Memory increase should be reasonable (not 100MB+ for 100 x 1MB responses)
    assert!(memory_increase < 200_000_000, // 200MB limit
            "Memory increased by {} bytes, expected <200MB", memory_increase);
    
    server.shutdown().await;
}
```

### 3. JSONPath Processing Load Tests

```rust
#[tokio::test]
async fn test_concurrent_jsonpath_processing() {
    // Create 50 different complex JSON structures
    let test_data: Vec<serde_json::Value> = (0..50).map(|i| {
        create_complex_nested_json(i, 1000) // 1000 items each
    }).collect();
    
    let expressions = vec![
        compile_jsonpath("$.users[*].profile.name").unwrap(),
        compile_jsonpath("$.data[*].metrics.values[*]").unwrap(),
        compile_jsonpath("$..tags[*]").unwrap(),
        compile_jsonpath("$.events[*].timestamp").unwrap(),
    ];
    
    let start = Instant::now();
    
    // Process all combinations concurrently (200 total operations)
    let handles: Vec<_> = test_data.iter().enumerate().flat_map(|(data_idx, json)| {
        expressions.iter().enumerate().map(move |(expr_idx, expr)| {
            let json_clone = json.clone();
            let expr_clone = expr.clone();
            
            tokio::spawn(async move {
                let config = TimeoutConfig::for_jsonpath();
                let result = evaluate_jsonpath_with_timeout(&expr_clone, &json_clone, &config).await;
                (data_idx, expr_idx, result.is_ok())
            })
        })
    }).collect();
    
    let results: Vec<_> = futures::future::join_all(handles).await;
    let total_time = start.elapsed();
    
    // Most should succeed (some may timeout with complex expressions)
    let success_count = results.iter().filter(|r| r.as_ref().unwrap().2).count();
    assert!(success_count >= 180, "At least 90% should succeed, got {}", success_count);
    
    // Should complete without excessive blocking
    assert!(total_time < Duration::from_secs(60),
            "JSONPath load test took {:?}, expected <60s", total_time);
}
```

### 4. Error Recovery Load Tests

```rust
#[tokio::test]
async fn test_error_recovery_under_load() {
    let client = HttpClient::new().unwrap();
    
    // Servers with different failure rates
    let servers = vec![
        start_flaky_server(8400, 0.1).await, // 10% failure rate
        start_flaky_server(8401, 0.2).await, // 20% failure rate
        start_flaky_server(8402, 0.05).await, // 5% failure rate
    ];
    
    let start = Instant::now();
    let mut total_requests = 0;
    let mut successful_requests = 0;
    
    // Send requests for 60 seconds with retry logic
    while start.elapsed() < Duration::from_secs(60) {
        let batch_handles: Vec<_> = (0..30).map(|i| {
            let client_clone = client.clone();
            let port = 8400 + (i % 3);
            
            tokio::spawn(async move {
                let mut attempts = 0;
                let max_attempts = 3;
                
                while attempts < max_attempts {
                    attempts += 1;
                    
                    match client_clone
                        .get(&format!("https://localhost:{}/flaky-endpoint", port))
                        .timeout_seconds(10)
                        .send()
                        .await
                    {
                        Ok(response) => {
                            response.collect_and_cache_headers().ok();
                            let _ = response.collect_body();
                            return Ok(());
                        }
                        Err(_) if attempts < max_attempts => {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            continue;
                        }
                        Err(e) => return Err(e),
                    }
                }
                
                unreachable!()
            })
        }).collect();
        
        let batch_results = futures::future::join_all(batch_handles).await;
        let batch_successes = batch_results.iter().filter(|r| r.is_ok()).count();
        
        total_requests += batch_results.len();
        successful_requests += batch_successes;
        
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    
    let success_rate = successful_requests as f64 / total_requests as f64;
    
    // Should achieve reasonable success rate even with flaky servers
    assert!(success_rate > 0.8, 
            "Success rate was {:.1}%, expected >80%", success_rate * 100.0);
    
    for server in servers {
        server.shutdown().await;
    }
}
```

## Success Criteria

✅ **High concurrency**: 1000+ concurrent connections without blocking
✅ **Sustained throughput**: >100 requests/second sustained load
✅ **Memory efficiency**: Memory usage remains reasonable under load
✅ **JSONPath scalability**: Complex processing handles concurrent load
✅ **Error resilience**: System maintains stability with partial failures
✅ **No thread exhaustion**: No spawn_blocking thread pool issues

## Dependencies

**Prerequisites**: 
- All milestones completed
- Integration tests passing
- Performance benchmarks baseline established

**Validates**: 
- Production readiness under load
- Non-blocking architecture working correctly

## Execution Commands

```bash
# Run load tests
cargo test load_tests --package quyc_client --release -- --nocapture --test-threads=1

# Extended load testing
cargo test load_tests --package quyc_client --release -- --nocapture --ignored

# With memory monitoring
valgrind cargo test test_memory_usage_under_load --package quyc_client
```

## File References

- **Load Tests**: `packages/client/tests/load_*.rs` (to be created)
- **Mock Servers**: Shared with integration tests
- **Memory Helpers**: `packages/client/tests/helpers/memory.rs` (to be created)