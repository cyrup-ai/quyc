# Fix JSONPath Evaluator Blocking

## Violation Description

**File**: [`packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs:110`](../packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs#L110)

**Current Issue**: 
```rust
// SPAWN_BLOCKING VIOLATION
let evaluation_task = tokio::task::spawn_blocking(move || {
    Self::evaluate_internal_with_cancellation(&expression_for_task, &json_clone, cancel_clone)
});
```

**Production Impact**:
- ❌ Thread pool exhaustion during high JSONPath processing load
- ❌ Blocking system threads for extended CPU work
- ❌ Poor resource utilization and potential deadlocks

## Existing Solution Pattern

**Reference Implementation**: [`packages/client/src/jsonpath/stream_processor/core.rs:42-75`](../packages/client/src/jsonpath/stream_processor/core.rs#L42-75)

The codebase has comprehensive JSONPath stream processing infrastructure that handles CPU-intensive work cooperatively.

## Task Implementation

### 1. Replace `spawn_blocking` with Stream Processing

**Remove the blocking approach**:
```rust
// REMOVE this entire approach
let evaluation_task = tokio::task::spawn_blocking(move || {
    Self::evaluate_internal_with_cancellation(&expression_for_task, &json_clone, cancel_clone)
});
```

**Replace with existing stream processor pattern**:
```rust
pub async fn evaluate_with_timeout(
    expression: &CompiledExpression,
    json: &serde_json::Value,
    config: &TimeoutConfig,
) -> JsonPathResult<serde_json::Value> {
    let start_time = Instant::now();
    
    // Use existing stream processor instead of spawn_blocking
    let processor = JsonStreamProcessor::<serde_json::Value>::new(&expression.raw_expression);
    
    // Create single-chunk iterator for evaluation
    let json_bytes = serde_json::to_vec(json)
        .map_err(|e| JsonPathError::ParseError(e.to_string()))?;
    let chunk = HttpChunk::Data(json_bytes);
    let chunks = std::iter::once(chunk);
    
    // Process using existing cooperative patterns
    let result_stream = processor.process_chunks(chunks);
    
    // Collect with timeout using ystream patterns  
    let results = AsyncStream::collect_with_timeout(result_stream, config.timeout_duration)
        .await
        .map_err(|_| JsonPathError::Timeout(config.timeout_duration))?;
    
    let elapsed = start_time.elapsed();
    if config.log_timeouts {
        log::debug!("JSONPath evaluation completed in {elapsed:?}");
    }
    
    // Return first result or default
    Ok(results.into_iter().next().unwrap_or_default())
}
```

### 2. Add Required Imports

```rust
// REMOVE blocking imports
use tokio::task::spawn_blocking;

// ADD cooperative processing imports
use crate::jsonpath::stream_processor::JsonStreamProcessor;
use crate::protocols::types::HttpChunk;
use ystream::AsyncStream;
use std::time::Instant;
```

### 3. Implement Cooperative Timeout Handling

**Add timeout wrapper for ystream**:
```rust
impl AsyncStream<serde_json::Value, 1024> {
    /// Collect stream results with timeout using cooperative patterns
    pub async fn collect_with_timeout(
        mut self,
        timeout: Duration,
    ) -> Result<Vec<serde_json::Value>, TimeoutError> {
        let start_time = Instant::now();
        let mut results = Vec::new();
        
        // Use cooperative yielding instead of blocking
        while let Some(item) = self.next() {
            results.push(item);
            
            // Check timeout cooperatively  
            if start_time.elapsed() > timeout {
                return Err(TimeoutError::Exceeded(timeout));
            }
            
            // Cooperative yield for long-running processing
            if results.len() % 100 == 0 {
                tokio::task::yield_now().await;
            }
        }
        
        Ok(results)
    }
}

#[derive(Debug)]
pub enum TimeoutError {
    Exceeded(Duration),
}
```

### 4. Update Cancellation Handling

**Replace cancellation token with cooperative approach**:
```rust
pub async fn evaluate_with_cancellation(
    expression: &CompiledExpression, 
    json: &serde_json::Value,
    cancel_token: CancellationToken,
) -> JsonPathResult<serde_json::Value> {
    let processor = JsonStreamProcessor::<serde_json::Value>::new(&expression.raw_expression);
    
    let json_bytes = serde_json::to_vec(json)
        .map_err(|e| JsonPathError::ParseError(e.to_string()))?;
    let chunk = HttpChunk::Data(json_bytes);
    let chunks = std::iter::once(chunk);
    
    let mut result_stream = processor.process_chunks(chunks);
    let mut results = Vec::new();
    
    // Process with cooperative cancellation checking
    while let Some(item) = result_stream.next() {
        if cancel_token.is_cancelled() {
            return Err(JsonPathError::Cancelled);
        }
        
        results.push(item);
        
        // Cooperative yield every 50 results
        if results.len() % 50 == 0 {
            tokio::task::yield_now().await;
        }
    }
    
    Ok(results.into_iter().next().unwrap_or_default())
}
```

## Success Criteria

✅ **No `spawn_blocking`**: All blocking thread usage removed
✅ **Uses existing patterns**: Leverages `JsonStreamProcessor` infrastructure
✅ **Cooperative processing**: CPU-intensive work yields appropriately  
✅ **Timeout handling**: Maintains timeout and cancellation semantics
✅ **Memory efficiency**: No unnecessary JSON cloning
✅ **Performance maintained**: No regression in processing speed

## Dependencies

**Prerequisites**: 
- Milestone 0 completed (HTTP protocols working for chunk processing)

**Enables**:
- Non-blocking JSONPath evaluation in streaming scenarios
- Better resource utilization under load
- Integration with existing ystream architecture

## Testing Verification

```rust
#[tokio::test]
async fn test_non_blocking_jsonpath_evaluation() {
    let expression = compile_jsonpath("$.users[*].name").unwrap();
    let json = serde_json::json!({
        "users": [
            {"name": "Alice", "id": 1},
            {"name": "Bob", "id": 2},
            {"name": "Charlie", "id": 3}
        ]
    });
    
    let config = TimeoutConfig {
        timeout_duration: Duration::from_secs(5),
        log_timeouts: true,
    };
    
    let start = Instant::now();
    
    // This should NOT block the runtime
    let result = evaluate_with_timeout(&expression, &json, &config).await;
    
    let elapsed = start.elapsed();
    assert!(result.is_ok(), "Evaluation should succeed");
    assert!(elapsed < Duration::from_millis(100), "Should complete quickly");
    
    // Verify result contains extracted names
    let result_value = result.unwrap();
    // Result should be array of names or similar structure
}

#[tokio::test]
async fn test_concurrent_jsonpath_evaluation() {
    let expression = compile_jsonpath("$.data[*]").unwrap();
    let json = create_large_json_test_data(1000); // 1000 items
    
    let config = TimeoutConfig {
        timeout_duration: Duration::from_secs(30),
        log_timeouts: false,
    };
    
    // Run 10 concurrent evaluations
    let handles: Vec<_> = (0..10).map(|_| {
        let expr = expression.clone();
        let data = json.clone();
        let cfg = config.clone();
        
        tokio::spawn(async move {
            evaluate_with_timeout(&expr, &data, &cfg).await
        })
    }).collect();
    
    let start = Instant::now();
    let results: Vec<_> = futures::future::join_all(handles).await;
    let elapsed = start.elapsed();
    
    // All should succeed without thread pool exhaustion
    assert!(results.iter().all(|r| r.is_ok()), "All evaluations should succeed");
    assert!(elapsed < Duration::from_secs(10), "Should complete without blocking");
}

#[tokio::test]
async fn test_timeout_handling() {
    let expression = compile_jsonpath("$..*").unwrap(); // Complex expression
    let json = create_deeply_nested_json(1000); // Very large/complex JSON
    
    let config = TimeoutConfig {
        timeout_duration: Duration::from_millis(100), // Very short timeout
        log_timeouts: true,
    };
    
    let result = evaluate_with_timeout(&expression, &json, &config).await;
    
    // Should timeout gracefully, not block forever
    assert!(matches!(result, Err(JsonPathError::Timeout(_))));
}
```

## File References

- **Fix Location**: [`packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs:110`](../packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs#L110)
- **Stream Processor**: [`packages/client/src/jsonpath/stream_processor/core.rs`](../packages/client/src/jsonpath/stream_processor/core.rs)
- **ystream Integration**: [`tmp/ystream/src/lib.rs`](../tmp/ystream/src/lib.rs)
- **Chunk Types**: [`packages/client/src/protocols/types.rs`](../packages/client/src/protocols/types.rs)