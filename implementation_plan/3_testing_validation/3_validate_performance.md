# Validate Zero-Allocation Streaming Performance

## Task Description

Final validation that all fixes maintain the zero-allocation, streaming-first architecture and deliver the expected performance characteristics compared to the original blocking implementations.

## Validation Categories

### 1. Memory Allocation Validation

**Create validation test**: `packages/client/tests/allocation_validation.rs`

```rust
#[tokio::test]
async fn validate_zero_allocation_streaming() {
    use tracking_allocator::TrackingAllocator;
    
    // Track allocations during streaming operations
    let tracker = TrackingAllocator::new();
    let _guard = tracker.enable();
    
    let client = HttpClient::new().unwrap();
    let server = start_streaming_mock_server(8500, create_large_streaming_data()).await;
    
    let baseline_allocations = tracker.allocated_bytes();
    
    // Stream large response without collecting
    let stream = client
        .get("https://localhost:8500/streaming-data")
        .send_stream()
        .await
        .unwrap();
    
    let mut processed_chunks = 0;
    let mut total_bytes = 0;
    
    let mut chunk_stream = stream.chunks();
    while let Some(chunk) = chunk_stream.next().await {
        let chunk = chunk.unwrap();
        total_bytes += chunk.len();
        processed_chunks += 1;
        
        // Process chunk immediately (don't accumulate)
        process_chunk_immediately(&chunk);
    }
    
    let final_allocations = tracker.allocated_bytes();
    let net_allocation = final_allocations - baseline_allocations;
    
    // Should process significant data with minimal allocation increase
    assert!(total_bytes > 10_000_000, "Should process >10MB of data");
    assert!(processed_chunks > 1000, "Should process >1000 chunks");
    
    // Zero-allocation: net allocation should be minimal
    let allocation_ratio = net_allocation as f64 / total_bytes as f64;
    assert!(allocation_ratio < 0.1, 
            "Allocation ratio {:.3} too high for zero-allocation streaming", allocation_ratio);
    
    server.shutdown().await;
}

#[tokio::test]
async fn validate_streaming_vs_collecting_memory() {
    let test_data = create_50mb_test_data();
    let server = start_mock_server(8501, test_data).await;
    let client = HttpClient::new().unwrap();
    
    // Method 1: Traditional collecting (baseline)
    let memory_before_collect = get_memory_usage();
    let response1 = client.get("https://localhost:8501/data").send().await.unwrap();
    let _collected_body = response1.collect_body().unwrap(); // Collects all in memory
    let memory_after_collect = get_memory_usage();
    let collect_memory_usage = memory_after_collect - memory_before_collect;
    
    // Method 2: Streaming processing  
    let memory_before_stream = get_memory_usage();
    let stream = client.get("https://localhost:8501/data").send_stream().await.unwrap();
    
    let mut processed_bytes = 0;
    let mut chunk_stream = stream.chunks();
    while let Some(chunk) = chunk_stream.next().await {
        let chunk = chunk.unwrap();
        processed_bytes += chunk.len();
        // Process immediately, don't store
    }
    
    let memory_after_stream = get_memory_usage();
    let stream_memory_usage = memory_after_stream - memory_before_stream;
    
    // Streaming should use significantly less memory
    let memory_improvement_ratio = stream_memory_usage as f64 / collect_memory_usage as f64;
    assert!(memory_improvement_ratio < 0.2, 
            "Streaming memory ratio {:.2} not better than collecting", memory_improvement_ratio);
    
    server.shutdown().await;
}
```

### 2. Latency and Throughput Validation

```rust
#[tokio::test]
async fn validate_connection_latency() {
    let client = HttpClient::new().unwrap();
    let server = start_mock_server(8502, serde_json::json!({"test": "data"})).await;
    
    let mut latencies = Vec::new();
    
    // Measure connection latency for 100 requests
    for _ in 0..100 {
        let start = Instant::now();
        
        let response = client
            .get("https://localhost:8502/latency-test")
            .send()
            .await
            .unwrap();
        
        let latency = start.elapsed();
        latencies.push(latency);
        
        // Ensure response processing works
        response.collect_and_cache_headers().unwrap();
        let _body = response.collect_body().unwrap();
    }
    
    // Calculate latency statistics
    latencies.sort();
    let p50 = latencies[50];
    let p95 = latencies[95];
    let p99 = latencies[99];
    
    // Non-blocking connections should have low latency
    assert!(p50 < Duration::from_millis(50), "P50 latency {:?} too high", p50);
    assert!(p95 < Duration::from_millis(200), "P95 latency {:?} too high", p95);
    assert!(p99 < Duration::from_millis(500), "P99 latency {:?} too high", p99);
    
    server.shutdown().await;
}

#[tokio::test]
async fn validate_throughput_scalability() {
    let client = HttpClient::new().unwrap();
    let server = start_mock_server(8503, serde_json::json!({"data": "test"})).await;
    
    let concurrency_levels = vec![1, 10, 50, 100];
    let mut throughput_results = Vec::new();
    
    for concurrency in concurrency_levels {
        let start = Instant::now();
        let requests_per_worker = 20;
        let total_requests = concurrency * requests_per_worker;
        
        let handles: Vec<_> = (0..concurrency).map(|_| {
            let client_clone = client.clone();
            tokio::spawn(async move {
                for _ in 0..requests_per_worker {
                    let response = client_clone
                        .get("https://localhost:8503/throughput-test")
                        .send()
                        .await
                        .unwrap();
                    
                    response.collect_and_cache_headers().unwrap();
                    let _body = response.collect_body().unwrap();
                }
            })
        }).collect();
        
        futures::future::join_all(handles).await;
        let elapsed = start.elapsed();
        
        let throughput = total_requests as f64 / elapsed.as_secs_f64();
        throughput_results.push((concurrency, throughput));
    }
    
    // Throughput should scale with concurrency (up to a point)
    assert!(throughput_results[1].1 > throughput_results[0].1 * 5.0, 
            "10x concurrency should provide >5x throughput");
    assert!(throughput_results[2].1 > throughput_results[1].1 * 2.0,
            "50x concurrency should provide >2x throughput over 10x");
    
    // Final throughput should be substantial
    let final_throughput = throughput_results.last().unwrap().1;
    assert!(final_throughput > 200.0, 
            "Final throughput {:.1} req/s should exceed 200 req/s", final_throughput);
    
    server.shutdown().await;
}
```

### 3. JSONPath Performance Validation

```rust
#[tokio::test]
async fn validate_jsonpath_cooperative_processing() {
    // Test that JSONPath processing doesn't block the runtime
    let large_json = create_deeply_nested_json(5000);
    let complex_expression = compile_jsonpath("$..**").unwrap(); // Very expensive
    
    let config = TimeoutConfig::for_large_data();
    
    // Start JSONPath processing
    let jsonpath_handle = tokio::spawn(async move {
        evaluate_jsonpath_with_timeout(&complex_expression, &large_json, &config).await
    });
    
    // Simultaneously run other operations
    let other_work_handle = tokio::spawn(async {
        let mut results = Vec::new();
        
        // This work should proceed without being blocked by JSONPath processing
        for i in 0..1000 {
            tokio::time::sleep(Duration::from_millis(1)).await;
            results.push(i * i);
        }
        
        results.len()
    });
    
    let start = Instant::now();
    
    // Both should complete
    let (jsonpath_result, other_work_result) = tokio::join!(jsonpath_handle, other_work_handle);
    let total_time = start.elapsed();
    
    // Other work should complete successfully (proving non-blocking)
    assert_eq!(other_work_result.unwrap(), 1000);
    
    // JSONPath may timeout, but shouldn't block other work
    assert!(total_time < Duration::from_secs(20), 
            "Total time {:?} indicates blocking behavior", total_time);
}
```

### 4. Resource Utilization Validation

```rust
#[tokio::test]
async fn validate_resource_utilization() {
    use sysinfo::{System, SystemExt, ProcessExt};
    
    let mut system = System::new_all();
    system.refresh_all();
    
    let process = system.process(sysinfo::get_current_pid().unwrap()).unwrap();
    let initial_cpu = process.cpu_usage();
    let initial_memory = process.memory();
    
    let client = HttpClient::new().unwrap();
    let servers = start_multiple_mock_servers(5, 8600).await;
    
    // Sustained workload for 30 seconds
    let workload_duration = Duration::from_secs(30);
    let start = Instant::now();
    
    let mut task_handles = Vec::new();
    
    while start.elapsed() < workload_duration {
        let batch: Vec<_> = (0..20).map(|i| {
            let client_clone = client.clone();
            let port = 8600 + (i % 5);
            
            tokio::spawn(async move {
                // Complete request cycle with JSONPath processing
                let response = client_clone
                    .get(&format!("https://localhost:{}/workload", port))
                    .send()
                    .await?;
                
                response.collect_and_cache_headers()?;
                let body = response.collect_body()?;
                
                let json: serde_json::Value = serde_json::from_slice(&body)?;
                let expr = compile_jsonpath("$.data[*].value")?;
                let config = TimeoutConfig::for_jsonpath();
                let _result = evaluate_jsonpath_with_timeout(&expr, &json, &config).await?;
                
                Ok::<_, Box<dyn std::error::Error>>(body.len())
            })
        }).collect();
        
        task_handles.extend(batch);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    
    // Wait for all tasks
    let results = futures::future::join_all(task_handles).await;
    let success_count = results.iter().filter(|r| r.is_ok()).count();
    
    system.refresh_all();
    let process = system.process(sysinfo::get_current_pid().unwrap()).unwrap();
    let final_cpu = process.cpu_usage();
    let final_memory = process.memory();
    
    // Should complete significant work
    assert!(success_count > 500, "Should complete >500 requests");
    
    // Resource usage should be reasonable
    let cpu_increase = final_cpu - initial_cpu;
    let memory_increase = final_memory - initial_memory;
    
    assert!(cpu_increase < 80.0, "CPU usage increase {:.1}% too high", cpu_increase);
    assert!(memory_increase < 100_000_000, // 100MB
            "Memory increase {} bytes too high", memory_increase);
    
    cleanup_servers(servers).await;
}
```

## Success Criteria

✅ **Zero-allocation confirmed**: Memory allocation ratio <10% of processed data
✅ **Streaming efficiency**: Streaming uses <20% memory of collecting approach
✅ **Low latency**: P95 connection latency <200ms, P99 <500ms  
✅ **High throughput**: >200 requests/second at 100x concurrency
✅ **Non-blocking processing**: JSONPath doesn't block other async operations
✅ **Resource efficiency**: CPU increase <80%, memory increase <100MB under load

## Dependencies

**Prerequisites**: 
- All milestones completed
- Integration tests passing
- Performance benchmarks completed
- Load tests passing

**Final validation of**: 
- Complete system performance
- Production readiness
- Architecture goals achieved

## Execution Commands

```bash
# Run performance validation
cargo test validate_performance --package quyc_client --release -- --nocapture

# With detailed memory tracking
cargo test validate_zero_allocation_streaming --package quyc_client --features="allocation-tracking"

# Resource monitoring
cargo test validate_resource_utilization --package quyc_client -- --nocapture --ignored
```

## File References

- **Validation Tests**: `packages/client/tests/allocation_validation.rs`, `packages/client/tests/performance_validation.rs` (to be created)
- **Memory Tracking**: `packages/client/tests/helpers/tracking_allocator.rs` (to be created)
- **System Monitoring**: `packages/client/tests/helpers/system_monitor.rs` (to be created)