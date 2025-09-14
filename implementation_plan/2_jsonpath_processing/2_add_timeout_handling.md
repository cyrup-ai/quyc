# Add Cooperative JSONPath Timeout Handling

## Task Description

Implement comprehensive timeout handling for JSONPath processing using cooperative async patterns instead of blocking thread-based timeouts.

## Requirements

### 1. Async Timeout Wrapper for ystream

**Add to `packages/client/src/jsonpath/timeout/async_timeout.rs`**:
```rust
use std::time::{Duration, Instant};
use ystream::AsyncStream;
use tokio::time::sleep;

/// Cooperative timeout handling for AsyncStream operations
impl<T, const N: usize> AsyncStream<T, N> {
    /// Collect stream with cooperative timeout checking
    pub async fn collect_with_timeout(
        mut self, 
        timeout: Duration
    ) -> Result<Vec<T>, TimeoutError> {
        let start_time = Instant::now();
        let mut results = Vec::new();
        let mut check_interval = 0;
        
        while let Some(item) = self.next() {
            results.push(item);
            check_interval += 1;
            
            // Check timeout every 100 items to avoid excessive overhead
            if check_interval % 100 == 0 {
                if start_time.elapsed() > timeout {
                    return Err(TimeoutError::Exceeded {
                        timeout,
                        elapsed: start_time.elapsed(),
                        processed_items: results.len(),
                    });
                }
                
                // Cooperative yield to prevent monopolizing runtime
                tokio::task::yield_now().await;
            }
        }
        
        Ok(results)
    }
    
    /// Process stream with timeout and progress callback
    pub async fn process_with_timeout<F, R>(
        mut self,
        timeout: Duration,
        mut processor: F,
    ) -> Result<R, TimeoutError>
    where
        F: FnMut(T) -> Option<R>,
    {
        let start_time = Instant::now();
        let mut processed_count = 0;
        
        while let Some(item) = self.next() {
            if let Some(result) = processor(item) {
                return Ok(result);
            }
            
            processed_count += 1;
            
            // Check timeout every 50 items
            if processed_count % 50 == 0 {
                if start_time.elapsed() > timeout {
                    return Err(TimeoutError::Exceeded {
                        timeout,
                        elapsed: start_time.elapsed(),
                        processed_items: processed_count,
                    });
                }
                
                // Yield control for responsiveness
                tokio::task::yield_now().await;
            }
        }
        
        Err(TimeoutError::NoResult {
            timeout,
            processed_items: processed_count,
        })
    }
}

#[derive(Debug, Clone)]
pub enum TimeoutError {
    Exceeded {
        timeout: Duration,
        elapsed: Duration, 
        processed_items: usize,
    },
    NoResult {
        timeout: Duration,
        processed_items: usize,
    },
    Cancelled,
}

impl std::fmt::Display for TimeoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TimeoutError::Exceeded { timeout, elapsed, processed_items } => {
                write!(f, "Timeout exceeded: {:?} (elapsed: {:?}, processed: {} items)", 
                       timeout, elapsed, processed_items)
            }
            TimeoutError::NoResult { timeout, processed_items } => {
                write!(f, "No result found within timeout: {:?} (processed: {} items)", 
                       timeout, processed_items)
            }
            TimeoutError::Cancelled => write!(f, "Operation was cancelled"),
        }
    }
}

impl std::error::Error for TimeoutError {}
```

### 2. Cancellation Token Support

**Add cooperative cancellation handling**:
```rust
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

#[derive(Debug, Clone)]
pub struct CancellationToken {
    inner: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(AtomicBool::new(false)),
        }
    }
    
    pub fn cancel(&self) {
        self.inner.store(true, Ordering::Relaxed);
    }
    
    pub fn is_cancelled(&self) -> bool {
        self.inner.load(Ordering::Relaxed)
    }
    
    pub fn child_token(&self) -> Self {
        self.clone()
    }
}

impl<T, const N: usize> AsyncStream<T, N> {
    /// Process stream with cancellation support
    pub async fn process_with_cancellation<F, R>(
        mut self,
        cancel_token: CancellationToken,
        mut processor: F,
    ) -> Result<Option<R>, TimeoutError>
    where
        F: FnMut(T) -> Option<R>,
    {
        let mut processed_count = 0;
        
        while let Some(item) = self.next() {
            // Check cancellation every few items
            if processed_count % 25 == 0 && cancel_token.is_cancelled() {
                return Err(TimeoutError::Cancelled);
            }
            
            if let Some(result) = processor(item) {
                return Ok(Some(result));
            }
            
            processed_count += 1;
            
            // Yield for cancellation responsiveness
            if processed_count % 100 == 0 {
                tokio::task::yield_now().await;
            }
        }
        
        Ok(None)
    }
}
```

### 3. Enhanced Timeout Configuration

**Add comprehensive timeout configuration**:
```rust
#[derive(Debug, Clone)]
pub struct TimeoutConfig {
    /// Maximum duration for entire operation
    pub total_timeout: Duration,
    /// Timeout for individual processing steps
    pub step_timeout: Option<Duration>,
    /// Enable timeout logging
    pub log_timeouts: bool,
    /// Progress reporting interval
    pub progress_interval: Duration,
    /// Enable cooperative yielding
    pub enable_yielding: bool,
    /// Yield interval (number of processed items)
    pub yield_interval: usize,
}

impl TimeoutConfig {
    /// Create configuration optimized for JSONPath processing
    pub fn for_jsonpath() -> Self {
        Self {
            total_timeout: Duration::from_secs(30),
            step_timeout: Some(Duration::from_secs(5)),
            log_timeouts: false,
            progress_interval: Duration::from_secs(1),
            enable_yielding: true,
            yield_interval: 100,
        }
    }
    
    /// Create configuration for large data processing
    pub fn for_large_data() -> Self {
        Self {
            total_timeout: Duration::from_secs(300), // 5 minutes
            step_timeout: Some(Duration::from_secs(30)),
            log_timeouts: true,
            progress_interval: Duration::from_secs(5),
            enable_yielding: true,
            yield_interval: 1000,
        }
    }
    
    /// Create configuration for real-time processing
    pub fn for_realtime() -> Self {
        Self {
            total_timeout: Duration::from_millis(500),
            step_timeout: Some(Duration::from_millis(100)),
            log_timeouts: false,
            progress_interval: Duration::from_millis(50),
            enable_yielding: true,
            yield_interval: 10,
        }
    }
}
```

### 4. Timeout-Aware JSONPath Evaluator

**Update the main evaluator to use cooperative timeouts**:
```rust
pub async fn evaluate_jsonpath_with_timeout(
    expression: &CompiledExpression,
    json: &serde_json::Value,
    config: &TimeoutConfig,
) -> Result<serde_json::Value, JsonPathError> {
    let start_time = Instant::now();
    let cancel_token = CancellationToken::new();
    
    // Convert JSON to processing stream
    let json_bytes = serde_json::to_vec(json)
        .map_err(|e| JsonPathError::ParseError(e.to_string()))?;
    let chunk = HttpChunk::Data(json_bytes);
    let chunks = std::iter::once(chunk);
    
    // Use existing stream processor with timeout wrapper
    let processor = JsonStreamProcessor::<serde_json::Value>::new(&expression.raw_expression);
    let result_stream = processor.process_chunks(chunks);
    
    // Apply timeout handling
    let results = match config.step_timeout {
        Some(step_timeout) => {
            // Process with step-by-step timeout checking
            result_stream.process_with_timeout(
                config.total_timeout,
                |value| {
                    // Custom processing logic here
                    if start_time.elapsed() > step_timeout {
                        None // Continue processing
                    } else {
                        Some(value) // Accept this result
                    }
                }
            ).await
        }
        None => {
            // Simple total timeout
            result_stream.collect_with_timeout(config.total_timeout).await
        }
    };
    
    // Handle timeout results
    match results {
        Ok(values) => {
            let result = values.into_iter().next().unwrap_or_default();
            
            if config.log_timeouts {
                let elapsed = start_time.elapsed();
                log::info!("JSONPath evaluation completed in {:?}", elapsed);
            }
            
            Ok(result)
        }
        Err(TimeoutError::Exceeded { timeout, elapsed, processed_items }) => {
            if config.log_timeouts {
                log::warn!("JSONPath evaluation timed out after {:?} (processed {} items)", 
                          elapsed, processed_items);
            }
            Err(JsonPathError::Timeout(timeout))
        }
        Err(TimeoutError::NoResult { processed_items, .. }) => {
            if config.log_timeouts {
                log::info!("JSONPath evaluation found no results (processed {} items)", 
                          processed_items);
            }
            Ok(serde_json::Value::Null)
        }
        Err(TimeoutError::Cancelled) => {
            Err(JsonPathError::Cancelled)
        }
    }
}
```

### 5. Progress Monitoring

**Add progress tracking for long-running operations**:
```rust
pub struct ProgressMonitor {
    start_time: Instant,
    last_report: Instant,
    processed_items: usize,
    report_interval: Duration,
    enable_logging: bool,
}

impl ProgressMonitor {
    pub fn new(config: &TimeoutConfig) -> Self {
        let now = Instant::now();
        Self {
            start_time: now,
            last_report: now,
            processed_items: 0,
            report_interval: config.progress_interval,
            enable_logging: config.log_timeouts,
        }
    }
    
    pub fn record_progress(&mut self, items_processed: usize) {
        self.processed_items += items_processed;
        
        if self.last_report.elapsed() >= self.report_interval {
            if self.enable_logging {
                let elapsed = self.start_time.elapsed();
                let rate = self.processed_items as f64 / elapsed.as_secs_f64();
                log::debug!("JSONPath progress: {} items processed in {:?} ({:.1} items/sec)", 
                           self.processed_items, elapsed, rate);
            }
            self.last_report = Instant::now();
        }
    }
    
    pub fn elapsed(&self) -> Duration {
        self.start_time.elapsed()
    }
    
    pub fn items_per_second(&self) -> f64 {
        let elapsed_secs = self.start_time.elapsed().as_secs_f64();
        if elapsed_secs > 0.0 {
            self.processed_items as f64 / elapsed_secs
        } else {
            0.0
        }
    }
}
```

## Success Criteria

✅ **Cooperative timeouts**: No blocking thread usage for timeout handling
✅ **Cancellation support**: Graceful operation cancellation
✅ **Progress monitoring**: Visibility into long-running operations
✅ **Configurable timeouts**: Different timeout strategies for different scenarios
✅ **Memory efficiency**: No excessive overhead from timeout checking
✅ **Responsive yielding**: Operations yield control appropriately

## Dependencies

**Prerequisites**: 
- Task 0 (evaluator blocking fix) for stream processing foundation

**Enables**:
- Robust JSONPath processing under load
- Responsive cancellation of long-running operations
- Better resource management

## Testing Verification

```rust
#[tokio::test]
async fn test_jsonpath_timeout_handling() {
    // Create complex JSONPath that would take time to process
    let complex_json = create_deeply_nested_json(1000);
    let expression = compile_jsonpath("$..**").unwrap(); // Match everything
    
    let config = TimeoutConfig {
        total_timeout: Duration::from_millis(100), // Very short timeout
        step_timeout: None,
        log_timeouts: true,
        progress_interval: Duration::from_millis(10),
        enable_yielding: true,
        yield_interval: 10,
    };
    
    let start = Instant::now();
    let result = evaluate_jsonpath_with_timeout(&expression, &complex_json, &config).await;
    let elapsed = start.elapsed();
    
    // Should timeout quickly without blocking
    assert!(matches!(result, Err(JsonPathError::Timeout(_))));
    assert!(elapsed < Duration::from_millis(200)); // Should be close to timeout
}

#[tokio::test]
async fn test_jsonpath_cancellation() {
    let large_json = create_large_json_array(10000);
    let expression = compile_jsonpath("$[*].data").unwrap();
    let cancel_token = CancellationToken::new();
    
    let token_clone = cancel_token.clone();
    tokio::spawn(async move {
        // Cancel after 50ms
        sleep(Duration::from_millis(50)).await;
        token_clone.cancel();
    });
    
    let processor = JsonStreamProcessor::new("$[*].data");
    let stream = processor.process_json_value(&large_json);
    
    let result = stream.process_with_cancellation(cancel_token, |value| {
        Some(value) // Accept first result
    }).await;
    
    // Should be cancelled
    assert!(matches!(result, Err(TimeoutError::Cancelled)));
}

#[tokio::test]
async fn test_progress_monitoring() {
    let json = create_large_json_array(1000);
    let expression = compile_jsonpath("$[*]").unwrap();
    
    let config = TimeoutConfig {
        total_timeout: Duration::from_secs(10),
        step_timeout: None,
        log_timeouts: true,
        progress_interval: Duration::from_millis(100),
        enable_yielding: true,
        yield_interval: 50,
    };
    
    let result = evaluate_jsonpath_with_timeout(&expression, &json, &config).await;
    
    // Should complete successfully with progress logging
    assert!(result.is_ok());
}
```

## File References

- **New Module**: `packages/client/src/jsonpath/timeout/async_timeout.rs` (to be created)
- **Timeout Config**: `packages/client/src/jsonpath/timeout/config.rs` (to be created)
- **Progress Monitor**: `packages/client/src/jsonpath/timeout/progress.rs` (to be created)
- **Integration Point**: [`packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs`](../packages/client/src/jsonpath/core_evaluator/evaluator/timeout_handler.rs)