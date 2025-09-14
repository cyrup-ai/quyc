# Fix HTTP/3 Strategy Blocking

## Violation Description

**File**: [`packages/client/src/protocols/h3/strategy/core.rs:232,246,345,349`](../packages/client/src/protocols/h3/strategy/core.rs#L232)

**Current Issue**: 
```rust
// MULTIPLE BLOCKING VIOLATIONS
handle.block_on(async move {
    for chunk in body_stream.collect() {
        emit!(sender, chunk); // BLOCKING THE RUNTIME!
    }
});
```

**Production Impact**:
- ❌ Runtime blocking during HTTP/3 streaming operations
- ❌ Prevents HTTP/3 multiplexing benefits
- ❌ Memory pressure from blocked async tasks
- ❌ Eliminates zero-allocation streaming gains

## Existing Solution Pattern

**Reference Pattern**: [`tmp/ystream/src/stream.rs`](../tmp/ystream/src/stream.rs) and existing implementations

The codebase has ystream integration patterns that provide cooperative streaming without runtime blocking.

## Task Implementation

### 1. Replace All `block_on` Calls

**Location 1 - Line 232**:
```rust
// BEFORE: Runtime blocking
handle.block_on(async move {
    for chunk in body_stream.collect() {
        emit!(sender, chunk);
    }
});

// AFTER: Cooperative execution
spawn_task(move || {
    for chunk in body_stream.collect() {
        emit!(sender, chunk);
        
        // Cooperative yielding for high-throughput scenarios
        if should_yield_cooperative() {
            std::thread::yield_now();
        }
    }
    emit!(sender, HttpChunk::End);
});
```

### 2. Add Required Imports
```rust
// ADD these imports at top of file
use ystream::{spawn_task, emit};
use std::thread;
```

### 3. Remove Blocking Dependencies
```rust
// REMOVE these blocking imports
use futures::executor::block_on;
use tokio::runtime::Handle;
```

### 4. Implement Cooperative Yielding Helper
```rust
// ADD helper function
fn should_yield_cooperative() -> bool {
    // Yield every 1000 chunks to maintain cooperativeness
    static mut CHUNK_COUNT: usize = 0;
    unsafe {
        CHUNK_COUNT += 1;
        CHUNK_COUNT % 1000 == 0
    }
}
```

## Success Criteria

✅ **No `block_on` usage**: All blocking calls at lines 232, 246, 345, 349 removed
✅ **Uses `spawn_task`**: Leverages ystream cooperative task spawning
✅ **Maintains streaming**: HTTP/3 multiplexing benefits preserved  
✅ **Cooperative yielding**: Prevents monopolizing runtime threads
✅ **Error handling**: Proper error propagation maintained

## Dependencies

**Prerequisites**: 
- Task 0 (HTTP/2 fix) completed first for consistency

**Provides foundation for**: 
- HTTP/3 protocol operations
- QUIC multiplexing benefits
- Zero-allocation streaming performance

## Testing Verification

```rust
#[tokio::test]
async fn test_non_blocking_http3_streaming() {
    let start = Instant::now();
    
    // Create large body stream to test non-blocking behavior
    let large_stream = create_large_body_stream(10000); // 10k chunks
    
    // This should NOT block the runtime
    let http3_stream = http3_strategy.process_body_stream(large_stream);
    
    // Should return immediately (stream creation is non-blocking)
    let creation_time = start.elapsed();
    assert!(creation_time < Duration::from_millis(10));
    
    // Process stream without blocking
    let processed_chunks = http3_stream.collect().await;
    assert_eq!(processed_chunks.len(), 10000);
    
    // Total time should be reasonable (not blocked)
    let total_time = start.elapsed();
    assert!(total_time < Duration::from_secs(5));
}
```

## File References

- **Fix Location**: [`packages/client/src/protocols/h3/strategy/core.rs`](../packages/client/src/protocols/h3/strategy/core.rs)
- **ystream Patterns**: [`tmp/ystream/src/task.rs`](../tmp/ystream/src/task.rs)
- **Cooperative Patterns**: [`tmp/ystream/src/stream.rs`](../tmp/ystream/src/stream.rs)