# Fix HTTP Response Body Collection

## Violation Description

**File**: [`packages/client/src/http/response/core.rs:263`](../packages/client/src/http/response/core.rs#L263)

**Current Issue**: 
```rust
// PLACEHOLDER VIOLATION - COMPLETE DATA LOSS
pub fn collect_body(&self) -> Vec<u8> {
    // For now, return cached body or empty
    if let Ok(cache) = self.cached_body.read() {
        if let Some(ref cached_body) = *cache {
            return cached_body.clone();
        }
    }
    Vec::new() // RETURNS EMPTY - TOTAL DATA LOSS!
}
```

**Production Impact**:
- ❌ **COMPLETE LOSS** of HTTP response bodies (JSON, HTML, binary data)
- ❌ Application-breaking data loss in production
- ❌ Silent failures in data processing pipelines

## Existing Solution Pattern

**Reference Pattern**: [`packages/client/src/protocols/response_converter.rs:85-120`](../packages/client/src/protocols/response_converter.rs#L85-120)

The codebase contains comprehensive body stream collection patterns that handle various content types.

## Task Implementation

### 1. Add Required Types and Imports

```rust
// ADD to top of file
use crate::protocols::response_converter::{HttpChunk};
use crate::protocols::types::{ResponseSource, ResponseError};

// ADD error type
#[derive(Debug)]
pub enum ResponseError {
    StreamError(String),
    SourceError(String),
    MemoryLimit(usize),
}
```

### 2. Replace Placeholder with Actual Implementation

```rust
pub fn collect_body(&self) -> Result<Vec<u8>, ResponseError> {
    // Check cache first
    if let Ok(cache) = self.cached_body.read() {
        if let Some(ref cached_body) = *cache {
            return Ok(cached_body.clone());
        }
    }
    
    // Collect from stream using existing patterns
    let body_data = match &self.response_source {
        ResponseSource::Stream(chunk_stream) => {
            let mut buffer = Vec::with_capacity(8192); // Pre-allocate reasonable size
            
            // Use existing chunk stream collection
            for chunk in chunk_stream.body_chunks() {
                match chunk {
                    HttpChunk::Data(data) | HttpChunk::Body(data) | HttpChunk::Chunk(data) => {
                        buffer.extend_from_slice(&data);
                        
                        // Memory limit check for large responses
                        if buffer.len() > 100_000_000 { // 100MB limit
                            return Err(ResponseError::MemoryLimit(buffer.len()));
                        }
                    }
                    HttpChunk::End => break,
                    HttpChunk::Error(e) => return Err(ResponseError::StreamError(e)),
                }
            }
            buffer
        }
        ResponseSource::Cached { body, .. } => body.clone(),
        ResponseSource::Error(e) => return Err(ResponseError::SourceError(e.clone())),
    };
    
    // Cache collected body for future access
    if let Ok(mut cache) = self.cached_body.write() {
        *cache = Some(body_data.clone());
    }
    
    Ok(body_data) // ACTUAL DATA, not empty!
}
```

### 3. Add Body Stream Interface Methods

**Add to response stream interface**:
```rust
impl ResponseStream {
    // ADD method for body chunk iteration
    pub fn body_chunks(&self) -> impl Iterator<Item = HttpChunk> {
        // Skip header chunks and return only body data
        self.chunks.iter().skip_while(|chunk| {
            matches!(chunk, HttpChunk::Headers(_) | HttpChunk::HeadersEnd)
        }).cloned()
    }
}
```

### 4. Add Convenience Methods

```rust
impl HttpResponse {
    /// Collect body as UTF-8 string
    pub fn text(&self) -> Result<String, ResponseError> {
        let bytes = self.collect_body()?;
        String::from_utf8(bytes)
            .map_err(|e| ResponseError::StreamError(format!("UTF-8 decode error: {}", e)))
    }
    
    /// Collect body and parse as JSON
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, ResponseError> {
        let text = self.text()?;
        serde_json::from_str(&text)
            .map_err(|e| ResponseError::StreamError(format!("JSON parse error: {}", e)))
    }
}
```

## Success Criteria

✅ **Real body data**: Actual HTTP response body collected, not empty Vec
✅ **Memory safety**: Memory limits prevent excessive allocation
✅ **Stream processing**: Efficient chunk-by-chunk collection
✅ **Error handling**: Proper error types and propagation  
✅ **Caching**: Body cached for subsequent access
✅ **Type safety**: Returns Result<Vec<u8>, ResponseError> instead of Vec<u8>

## Dependencies

**Prerequisites**: 
- Milestone 0 completed (HTTP protocols working)
- Task 0 (header collection) for consistent patterns

**Enables**:
- JSON response processing
- Binary data handling
- File download functionality
- Response caching

## Testing Verification

```rust
#[tokio::test]
async fn test_body_collection_real_data() {
    let test_body = b"Hello, World! This is test response body data.";
    let response = create_test_response_with_body(test_body);
    
    // Collect body
    let collected_body = response.collect_body().unwrap();
    
    // Verify actual data is collected
    assert_eq!(collected_body, test_body);
    assert!(!collected_body.is_empty(), "Body should not be empty");
}

#[tokio::test]
async fn test_large_body_memory_limit() {
    // Create response with 200MB body (exceeds 100MB limit)
    let large_body = vec![0u8; 200_000_000];
    let response = create_test_response_with_body(&large_body);
    
    // Should return memory limit error
    let result = response.collect_body();
    assert!(matches!(result, Err(ResponseError::MemoryLimit(_))));
}

#[tokio::test]
async fn test_json_parsing() {
    let json_body = br#"{"message": "Hello", "count": 42}"#;
    let response = create_test_response_with_body(json_body);
    
    #[derive(serde::Deserialize, PartialEq, Debug)]
    struct TestData {
        message: String,
        count: i32,
    }
    
    let parsed: TestData = response.json().unwrap();
    assert_eq!(parsed.message, "Hello");
    assert_eq!(parsed.count, 42);
}
```

## File References

- **Fix Location**: [`packages/client/src/http/response/core.rs:263`](../packages/client/src/http/response/core.rs#L263)
- **Pattern Source**: [`packages/client/src/protocols/response_converter.rs`](../packages/client/src/protocols/response_converter.rs)
- **Chunk Types**: [`packages/client/src/protocols/types.rs`](../packages/client/src/protocols/types.rs)