# Performance Benchmarks for All Fixes

## Task Description

Performance testing to ensure that all fixes maintain or improve performance compared to the blocking implementations, validating zero-allocation and streaming-first architecture.

## Benchmark Categories

### 1. HTTP Connection Performance

**Create benchmark file**: `packages/client/benches/connection_performance.rs`

```rust
use criterion::{criterion_group, criterion_main, Criterion, BenchmarkId};
use quyc_client::HttpClient;
use std::time::Duration;

fn bench_http2_connection_creation(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    c.bench_function("http2_connection_non_blocking", |b| {
        b.to_async(&rt).iter(|| async {
            let client = HttpClient::new().unwrap();
            // Connection creation should be instant (non-blocking)
            let stream = client.create_http2_connection(mock_tcp_stream()).await;
            stream
        })
    });
}

fn bench_http3_connection_creation(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    c.bench_function("http3_connection_non_blocking", |b| {
        b.to_async(&rt).iter(|| async {
            let client = HttpClient::new().unwrap();
            let stream = client.create_http3_connection(mock_quic_stream()).await;
            stream
        })
    });
}

fn bench_concurrent_connections(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    let sizes = vec![10, 50, 100, 500];
    
    for size in sizes {
        c.bench_with_input(
            BenchmarkId::new("concurrent_connections", size),
            &size,
            |b, &size| {
                b.to_async(&rt).iter(|| async move {
                    let client = HttpClient::new().unwrap();
                    
                    let handles: Vec<_> = (0..size).map(|_| {
                        let client_clone = client.clone();
                        tokio::spawn(async move {
                            client_clone.create_http3_connection(mock_quic_stream()).await
                        })
                    }).collect();
                    
                    futures::future::join_all(handles).await
                })
            },
        );
    }
}

criterion_group!(
    connection_benches,
    bench_http2_connection_creation,
    bench_http3_connection_creation,
    bench_concurrent_connections
);
```

### 2. Response Processing Performance

```rust
fn bench_header_collection(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    let header_counts = vec![5, 20, 50, 100];
    
    for count in header_counts {
        c.bench_with_input(
            BenchmarkId::new("header_collection", count),
            &count,
            |b, &count| {
                b.to_async(&rt).iter(|| async move {
                    let response = create_test_response_with_header_count(count);
                    response.collect_and_cache_headers().unwrap();
                    response.headers().len()
                })
            },
        );
    }
}

fn bench_body_collection(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    let body_sizes = vec![1024, 10_240, 102_400, 1_024_000]; // 1KB to 1MB
    
    for size in body_sizes {
        c.bench_with_input(
            BenchmarkId::new("body_collection", size),
            &size,
            |b, &size| {
                b.to_async(&rt).iter(|| async move {
                    let body_data = vec![42u8; size];
                    let response = create_test_response_with_body(&body_data);
                    let collected = response.collect_body().unwrap();
                    collected.len()
                })
            },
        );
    }
}

criterion_group!(
    response_benches,
    bench_header_collection,
    bench_body_collection
);
```

### 3. JSONPath Processing Performance

```rust
fn bench_jsonpath_evaluation(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    let json_sizes = vec![100, 1000, 10000, 50000];
    
    for size in json_sizes {
        c.bench_with_input(
            BenchmarkId::new("jsonpath_evaluation", size),
            &size,
            |b, &size| {
                b.to_async(&rt).iter(|| async move {
                    let json = create_large_json_array(size);
                    let expression = compile_jsonpath("$[*].id").unwrap();
                    let config = TimeoutConfig::for_jsonpath();
                    
                    evaluate_jsonpath_with_timeout(&expression, &json, &config).await.unwrap()
                })
            },
        );
    }
}

criterion_group!(jsonpath_benches, bench_jsonpath_evaluation);
```

### 4. Memory Usage Benchmarks

```rust
fn bench_memory_usage(c: &mut Criterion) {
    c.bench_function("memory_efficiency_large_response", |b| {
        b.iter(|| {
            let initial_memory = get_current_memory_usage();
            
            // Process large response
            let large_response = create_10mb_test_response();
            large_response.collect_and_cache_headers().unwrap();
            let _body = large_response.collect_body().unwrap();
            
            let peak_memory = get_current_memory_usage();
            let memory_increase = peak_memory - initial_memory;
            
            // Should not exceed 2x the response size
            assert!(memory_increase < 20_000_000); // 20MB limit for 10MB response
            
            memory_increase
        })
    });
}
```

## Success Criteria

✅ **Connection speed**: Non-blocking connections create in <10ms
✅ **Concurrent scalability**: 100+ concurrent connections handle efficiently  
✅ **Response processing**: Headers/body collection scales linearly
✅ **JSONPath performance**: Large JSON processing completes in reasonable time
✅ **Memory efficiency**: Memory usage stays within 2x response size
✅ **No performance regression**: Improvements over blocking implementations

## Dependencies

**Prerequisites**: 
- All milestones completed
- Integration tests passing

**Validates**: 
- Performance characteristics meet requirements
- Zero-allocation architecture maintained

## Execution Commands

```bash
# Run all benchmarks
cargo bench --package quyc_client

# Compare with baseline
cargo bench --package quyc_client -- --save-baseline before_fixes
# After implementing fixes
cargo bench --package quyc_client -- --baseline before_fixes

# Memory profiling
valgrind --tool=massif cargo bench memory_efficiency
```

## File References

- **Benchmarks**: `packages/client/benches/*.rs` (to be created)
- **Test Helpers**: `packages/client/tests/helpers/` (shared with integration tests)