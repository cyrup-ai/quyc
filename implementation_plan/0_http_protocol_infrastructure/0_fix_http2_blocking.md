# Fix HTTP/2 Connection Blocking

## Violation Description

**File**: [`packages/client/src/protocols/h2/connection.rs:178`](../packages/client/src/protocols/h2/connection.rs#L178)

**Current Issue**: 
```rust
// BLOCKING VIOLATION
match block_on(h2::client::Builder::new().handshake(io)) {
    Ok((mut send_request, _connection)) => {
        // Runtime blocked during handshake!
```

**Production Impact**:
- ❌ Blocks entire async runtime during HTTP/2 handshakes
- ❌ Eliminates concurrency benefits under load  
- ❌ Thread pool starvation in high-throughput scenarios
- ❌ Violates zero-allocation streaming architecture

## Existing Solution Pattern

**Reference Implementation**: [`packages/client/src/protocols/h2/streaming.rs:50-95`](../packages/client/src/protocols/h2/streaming.rs#L50-95)

The codebase already contains excellent non-blocking connection patterns that can be applied directly.

## Task Implementation

### 1. Remove Blocking Import
```rust
// REMOVE this import
use futures::executor::block_on;
```

### 2. Add Required Imports
```rust
// ADD these imports
use super::streaming::H2ConnectionManager;
use std::task::{Context, Poll};
use futures::task::noop_waker_ref;
```

### 3. Replace Blocking Connection Logic
Replace the entire function with the streaming pattern:

```rust
pub fn connect_http2<T>(&self, io: T) -> AsyncStream<HttpChunk, 1024> 
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Use the EXISTING establish_connection_stream pattern
    let connection_manager = H2ConnectionManager::new();
    let connection_stream = connection_manager.establish_connection_stream(io);
    
    AsyncStream::with_channel(move |sender| {
        for connection_event in connection_stream {
            match connection_event {
                H2ConnectionChunk::Ready => {
                    // Connection established - proceed with request
                    emit!(sender, HttpChunk::Connected);
                }
                H2ConnectionChunk::Error(e) => {
                    emit!(sender, HttpChunk::Error(e));
                    return;
                }
            }
        }
    })
}
```

## Success Criteria

✅ **No `block_on` usage**: All blocking calls removed
✅ **Uses existing patterns**: Leverages `H2ConnectionManager::establish_connection_stream`
✅ **Maintains API**: Function signature and behavior preserved
✅ **Non-blocking**: Connection establishment doesn't block runtime
✅ **Error handling**: Proper error propagation maintained

## Dependencies

**Prerequisites**: None (foundational task)

**Provides foundation for**: 
- All HTTP/2 protocol operations
- Response processing (Milestone 1)
- Overall system streaming performance

## Testing Verification

```rust
#[tokio::test]
async fn test_non_blocking_http2_connection() {
    let start = Instant::now();
    
    // This should NOT block the runtime
    let connection_stream = client.connect_http2(mock_io);
    
    // Should return immediately (stream creation is non-blocking)
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_millis(10)); // Should be instant
    
    // Process stream asynchronously
    let mut chunks = Vec::new();
    for chunk in connection_stream {
        chunks.push(chunk);
    }
}
```

## File References

- **Fix Location**: [`packages/client/src/protocols/h2/connection.rs:178`](../packages/client/src/protocols/h2/connection.rs#L178)
- **Pattern Source**: [`packages/client/src/protocols/h2/streaming.rs`](../packages/client/src/protocols/h2/streaming.rs)
- **ystream Integration**: [`tmp/ystream/src/lib.rs`](../tmp/ystream/src/lib.rs)