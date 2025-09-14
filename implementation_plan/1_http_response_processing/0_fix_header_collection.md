# Fix HTTP Response Header Collection

## Violation Description

**File**: [`packages/client/src/http/response/core.rs:131`](../packages/client/src/http/response/core.rs#L131)

**Current Issue**: 
```rust
// PLACEHOLDER VIOLATION - COMPLETE DATA LOSS
pub fn collect_and_cache_headers(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // For now, return empty headers - actual collection would need access to the stream
    if let Ok(mut cache) = self.cached_headers.write() {
        *cache = Some(Vec::new()); // EMPTY HEADERS - DATA LOSS!
    }
    Ok(())
}
```

**Production Impact**:
- ❌ **COMPLETE LOSS** of HTTP headers (Content-Type, Authorization, etc.)
- ❌ Breaks caching, authentication, content negotiation
- ❌ Silent data corruption in production scenarios

## Existing Solution Pattern

**Reference Implementation**: [`packages/client/src/protocols/response_converter.rs:32-85`](../packages/client/src/protocols/response_converter.rs#L32-85)

The codebase contains comprehensive header parsing infrastructure that can be leveraged directly.

## Task Implementation

### 1. Add Required Imports

```rust
// ADD to top of file
use crate::protocols::response_converter::parse_http_response_headers;
use crate::protocols::types::{HttpChunk, ResponseSource};
```

### 2. Implement Actual Header Collection

Replace the placeholder function with real implementation:

```rust
pub fn collect_and_cache_headers(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Access headers from the response stream using existing converter patterns
    let headers = match &self.response_source {
        ResponseSource::Stream(chunk_stream) => {
            // Use existing response_converter::parse_http_response_headers
            let mut header_bytes = Vec::new();
            
            // Collect header chunks from stream
            for chunk in chunk_stream.peek_headers() {
                match chunk {
                    HttpChunk::Headers(header_data) => {
                        header_bytes.extend_from_slice(&header_data);
                    }
                    HttpChunk::HeadersEnd => break,
                    _ => continue,
                }
            }
            
            // Parse using existing parser (no placeholder!)
            if !header_bytes.is_empty() {
                let (_status, parsed_headers) = parse_http_response_headers(&header_bytes);
                parsed_headers.into_iter()
                    .map(|(name, value)| (name.to_string(), value.to_string()))
                    .collect()
            } else {
                Vec::new()
            }
        }
        ResponseSource::Cached { headers, .. } => headers.clone(),
        ResponseSource::Error(_) => Vec::new(),
    };
    
    // Cache parsed headers (ACTUAL DATA, not empty!)
    if let Ok(mut cache) = self.cached_headers.write() {
        *cache = Some(headers);
    }
    
    Ok(())
}
```

### 3. Add Stream Interface Methods

**Add to the response stream interface**:
```rust
impl ResponseStream {
    // ADD method for header peeking
    pub fn peek_headers(&self) -> impl Iterator<Item = HttpChunk> {
        // Implementation to peek at header chunks without consuming stream
        self.chunks.iter().take_while(|chunk| {
            matches!(chunk, HttpChunk::Headers(_) | HttpChunk::HeadersEnd)
        }).cloned()
    }
}
```

### 4. Update Response Source Types

**Ensure ResponseSource enum includes**:
```rust
pub enum ResponseSource {
    Stream(Box<dyn Iterator<Item = HttpChunk> + Send>),
    Cached { headers: Vec<(String, String)>, body: Vec<u8> },
    Error(String),
}
```

## Success Criteria

✅ **Real header data**: Actual HTTP headers collected, not empty Vec
✅ **Uses existing parser**: Leverages `parse_http_response_headers` function
✅ **Stream interface**: `peek_headers()` method allows non-destructive access
✅ **Proper caching**: Headers cached for subsequent access
✅ **Error handling**: Graceful handling of parsing failures

## Dependencies

**Prerequisites**: 
- Milestone 0 completed (HTTP protocols working)

**Enables**:
- Proper HTTP caching functionality
- Authentication header processing
- Content negotiation
- Task 1 (body collection)

## Testing Verification

```rust
#[tokio::test]
async fn test_header_collection_real_data() {
    // Create response with actual headers
    let response = create_test_response_with_headers(&[
        ("Content-Type", "application/json"),
        ("Content-Length", "1024"),
        ("Cache-Control", "max-age=3600"),
    ]);
    
    // Collect headers
    response.collect_and_cache_headers().unwrap();
    
    // Verify headers are actually collected
    let headers = response.headers();
    assert_eq!(headers.len(), 3, "Should collect all headers");
    assert_eq!(headers.get("Content-Type"), Some("application/json"));
    assert_eq!(headers.get("Content-Length"), Some("1024"));
    assert_eq!(headers.get("Cache-Control"), Some("max-age=3600"));
}

#[tokio::test]
async fn test_header_collection_no_data_loss() {
    let response = create_response_with_many_headers(100);
    
    response.collect_and_cache_headers().unwrap();
    
    let headers = response.headers();
    assert_eq!(headers.len(), 100, "No header data should be lost");
    
    // Verify specific headers exist
    assert!(headers.contains_key("Custom-Header-50"));
}
```

## File References

- **Fix Location**: [`packages/client/src/http/response/core.rs:131`](../packages/client/src/http/response/core.rs#L131)
- **Parser Source**: [`packages/client/src/protocols/response_converter.rs`](../packages/client/src/protocols/response_converter.rs)
- **Type Definitions**: [`packages/client/src/protocols/types.rs`](../packages/client/src/protocols/types.rs)