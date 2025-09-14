# Validate Non-Blocking Connection Behavior

## Task Description

Verify that HTTP/2 and HTTP/3 connections work correctly with non-blocking patterns and maintain expected performance characteristics.

## Validation Requirements

### 1. Basic Connection Tests

**Create test file**: `packages/client/tests/connection_validation.rs`

```rust
#[cfg(test)]
mod connection_tests {
    use super::*;
    use std::time::{Duration, Instant};
    use tokio_test;

    #[tokio::test]
    async fn test_http2_connection_non_blocking() {
        let start = Instant::now();
        
        // Connection creation should be instant (non-blocking)
        let connection_stream = create_http2_connection(mock_tcp_stream()).await;
        
        let creation_time = start.elapsed();
        assert!(creation_time < Duration::from_millis(10), 
                "Connection creation took {:?}, expected <10ms", creation_time);
        
        // Stream should be processable
        let mut chunks = Vec::new();
        for chunk in connection_stream.take(5) {
            chunks.push(chunk);
        }
        
        assert!(!chunks.is_empty(), "Connection stream should produce chunks");
    }

    #[tokio::test]  
    async fn test_http3_connection_non_blocking() {
        let start = Instant::now();
        
        // Connection creation should be instant (non-blocking)
        let connection_stream = create_http3_connection(mock_quic_stream()).await;
        
        let creation_time = start.elapsed();
        assert!(creation_time < Duration::from_millis(10),
                "Connection creation took {:?}, expected <10ms", creation_time);
                
        // Stream should be processable
        let mut chunks = Vec::new();
        for chunk in connection_stream.take(5) {
            chunks.push(chunk);
        }
        
        assert!(!chunks.is_empty(), "Connection stream should produce chunks");
    }
}
```

### 2. Concurrency Tests

```rust
#[tokio::test]
async fn test_concurrent_connections_no_blocking() {
    let start = Instant::now();
    
    // Create 100 concurrent connections
    let connections = futures::stream::iter(0..100)
        .map(|_| async {
            create_http2_connection(mock_tcp_stream()).await
        })
        .buffer_unordered(100)
        .collect::<Vec<_>>()
        .await;
    
    let total_time = start.elapsed();
    
    // Should complete quickly due to non-blocking nature
    assert!(total_time < Duration::from_secs(2), 
            "100 connections took {:?}, expected <2s", total_time);
    
    // All connections should be created
    assert_eq!(connections.len(), 100);
}
```

### 3. Memory Usage Validation

```rust
#[tokio::test]
async fn test_connection_memory_efficiency() {
    let initial_memory = get_memory_usage();
    
    // Create and process multiple connections
    for _ in 0..1000 {
        let stream = create_http2_connection(mock_tcp_stream()).await;
        // Process a few chunks to ensure connection works
        let _: Vec<_> = stream.take(3).collect();
    }
    
    let final_memory = get_memory_usage();
    let memory_increase = final_memory - initial_memory;
    
    // Memory increase should be minimal (zero-allocation design)
    assert!(memory_increase < 10_000_000, // 10MB
            "Memory increased by {} bytes, expected <10MB", memory_increase);
}
```

## Success Criteria

✅ **Non-blocking creation**: Connection streams create instantly (<10ms)
✅ **Concurrent handling**: 100+ concurrent connections work without blocking
✅ **Stream functionality**: Connections produce expected HTTP chunks
✅ **Memory efficiency**: Minimal memory increase during testing  
✅ **Error handling**: Proper error propagation in stream processing
✅ **Performance maintained**: No regression from blocking versions

## Dependencies

**Prerequisites**: 
- Task 0 (HTTP/2 blocking fix)
- Task 1 (HTTP/3 blocking fix)  
- Task 2 (import updates)

**Provides foundation for**:
- Milestone 1 (HTTP Response Processing)
- Milestone 2 (JSONPath Processing)
- Overall system reliability

## Test Execution

```bash
# Run connection validation tests
cargo nextest run connection_validation --package quyc_client

# Run with timeout to ensure no hanging
timeout 30s cargo test connection_validation --package quyc_client -- --nocapture

# Check for memory leaks
valgrind cargo test test_connection_memory_efficiency --package quyc_client
```

## Performance Benchmarks

```bash
# Benchmark connection creation speed
cargo bench connection_creation --package quyc_client

# Compare before/after performance
cargo bench http2_throughput --package quyc_client
cargo bench http3_throughput --package quyc_client
```

## File References

- **Test Location**: `packages/client/tests/connection_validation.rs` (to be created)
- **HTTP/2 Implementation**: [`packages/client/src/protocols/h2/connection.rs`](../packages/client/src/protocols/h2/connection.rs)  
- **HTTP/3 Implementation**: [`packages/client/src/protocols/h3/strategy/core.rs`](../packages/client/src/protocols/h3/strategy/core.rs)
- **Existing Test Patterns**: [`tests/`](../tests/)