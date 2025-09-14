# Add Response Stream Interface Methods

## Task Description

Implement stream interface methods required for header and body collection tasks to access HTTP chunks non-destructively and efficiently.

## Required Interface Methods

### 1. Header Peeking Interface

**Add to ResponseStream implementation**:
```rust
impl ResponseStream {
    /// Peek at header chunks without consuming the stream
    /// Returns an iterator over header-related chunks only
    pub fn peek_headers(&self) -> HeaderPeekIterator {
        HeaderPeekIterator {
            chunks: &self.chunks,
            position: 0,
        }
    }
    
    /// Get body chunks iterator, skipping headers
    pub fn body_chunks(&self) -> BodyChunkIterator {
        // Find where headers end and body begins
        let body_start = self.chunks.iter()
            .position(|chunk| matches!(chunk, HttpChunk::HeadersEnd))
            .map(|pos| pos + 1)
            .unwrap_or(0);
            
        BodyChunkIterator {
            chunks: &self.chunks,
            position: body_start,
        }
    }
}
```

### 2. Header Peek Iterator Implementation

```rust
pub struct HeaderPeekIterator<'a> {
    chunks: &'a [HttpChunk],
    position: usize,
}

impl<'a> Iterator for HeaderPeekIterator<'a> {
    type Item = &'a HttpChunk;
    
    fn next(&mut self) -> Option<Self::Item> {
        while self.position < self.chunks.len() {
            let chunk = &self.chunks[self.position];
            self.position += 1;
            
            match chunk {
                HttpChunk::Headers(_) | HttpChunk::Status(_) => {
                    return Some(chunk);
                }
                HttpChunk::HeadersEnd => {
                    return Some(chunk); // Include HeadersEnd, then stop
                }
                _ => {
                    // Found non-header chunk, headers section is complete
                    return None;
                }
            }
        }
        None
    }
}
```

### 3. Body Chunk Iterator Implementation

```rust
pub struct BodyChunkIterator<'a> {
    chunks: &'a [HttpChunk],
    position: usize,
}

impl<'a> Iterator for BodyChunkIterator<'a> {
    type Item = &'a HttpChunk;
    
    fn next(&mut self) -> Option<Self::Item> {
        while self.position < self.chunks.len() {
            let chunk = &self.chunks[self.position];
            self.position += 1;
            
            match chunk {
                HttpChunk::Data(_) | HttpChunk::Body(_) | HttpChunk::Chunk(_) => {
                    return Some(chunk);
                }
                HttpChunk::End => {
                    return Some(chunk); // Include End marker, then stop
                }
                _ => {
                    // Skip non-body chunks
                    continue;
                }
            }
        }
        None
    }
}
```

### 4. Stream State Management

```rust
impl ResponseStream {
    /// Check if the stream has been fully consumed
    pub fn is_complete(&self) -> bool {
        self.chunks.last()
            .map(|chunk| matches!(chunk, HttpChunk::End))
            .unwrap_or(false)
    }
    
    /// Get stream statistics
    pub fn stats(&self) -> StreamStats {
        let mut header_chunks = 0;
        let mut body_chunks = 0;
        let mut total_bytes = 0;
        
        for chunk in &self.chunks {
            match chunk {
                HttpChunk::Headers(data) | HttpChunk::Status(data) => {
                    header_chunks += 1;
                    total_bytes += data.len();
                }
                HttpChunk::Data(data) | HttpChunk::Body(data) | HttpChunk::Chunk(data) => {
                    body_chunks += 1;
                    total_bytes += data.len();
                }
                _ => {}
            }
        }
        
        StreamStats {
            header_chunks,
            body_chunks,
            total_bytes,
            is_complete: self.is_complete(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StreamStats {
    pub header_chunks: usize,
    pub body_chunks: usize,
    pub total_bytes: usize,
    pub is_complete: bool,
}
```

### 5. Efficient Chunk Access

```rust
impl ResponseStream {
    /// Get header data as concatenated bytes
    pub fn header_bytes(&self) -> Vec<u8> {
        let mut buffer = Vec::new();
        
        for chunk in self.peek_headers() {
            match chunk {
                HttpChunk::Headers(data) | HttpChunk::Status(data) => {
                    buffer.extend_from_slice(data);
                }
                HttpChunk::HeadersEnd => break,
                _ => {}
            }
        }
        
        buffer
    }
    
    /// Estimate total body size (for memory allocation)
    pub fn estimated_body_size(&self) -> Option<usize> {
        // Look for Content-Length header
        let header_bytes = self.header_bytes();
        let header_str = String::from_utf8_lossy(&header_bytes);
        
        if let Some(content_length) = extract_content_length(&header_str) {
            Some(content_length)
        } else {
            // Estimate based on current chunks
            let current_body_size: usize = self.body_chunks()
                .map(|chunk| match chunk {
                    HttpChunk::Data(data) | HttpChunk::Body(data) | HttpChunk::Chunk(data) => data.len(),
                    _ => 0,
                })
                .sum();
            
            Some(current_body_size.max(8192)) // At least 8KB estimate
        }
    }
}

fn extract_content_length(headers: &str) -> Option<usize> {
    for line in headers.lines() {
        if line.to_lowercase().starts_with("content-length:") {
            if let Some(value) = line.split(':').nth(1) {
                return value.trim().parse().ok();
            }
        }
    }
    None
}
```

## Success Criteria

✅ **Header peeking**: Non-destructive header access via `peek_headers()`
✅ **Body streaming**: Efficient body chunk iteration via `body_chunks()`
✅ **Iterator patterns**: Standard Rust iterator implementations
✅ **Memory efficiency**: No unnecessary cloning or allocation
✅ **Stream stats**: Useful metadata about stream state and size
✅ **Content-Length support**: Size estimation for memory pre-allocation

## Dependencies

**Prerequisites**: 
- Milestone 0 completed (HTTP protocols working)

**Required for**:
- Task 0 (header collection) 
- Task 1 (body collection)
- Efficient memory management

## Testing Verification

```rust
#[cfg(test)]
mod stream_interface_tests {
    use super::*;

    #[test]
    fn test_header_peeking() {
        let chunks = vec![
            HttpChunk::Status("HTTP/1.1 200 OK\r\n".as_bytes().to_vec()),
            HttpChunk::Headers("Content-Type: application/json\r\n".as_bytes().to_vec()),
            HttpChunk::Headers("Content-Length: 100\r\n".as_bytes().to_vec()),
            HttpChunk::HeadersEnd,
            HttpChunk::Data("body data here".as_bytes().to_vec()),
            HttpChunk::End,
        ];
        
        let stream = ResponseStream::new(chunks);
        
        let header_chunks: Vec<_> = stream.peek_headers().collect();
        assert_eq!(header_chunks.len(), 4); // Status + 2 Headers + HeadersEnd
        
        // Verify we can peek multiple times
        let header_chunks_2: Vec<_> = stream.peek_headers().collect();
        assert_eq!(header_chunks.len(), header_chunks_2.len());
    }

    #[test]
    fn test_body_chunks() {
        let chunks = vec![
            HttpChunk::Headers("Content-Length: 20\r\n".as_bytes().to_vec()),
            HttpChunk::HeadersEnd,
            HttpChunk::Data("first part".as_bytes().to_vec()),
            HttpChunk::Data("second part".as_bytes().to_vec()),
            HttpChunk::End,
        ];
        
        let stream = ResponseStream::new(chunks);
        
        let body_chunks: Vec<_> = stream.body_chunks().collect();
        assert_eq!(body_chunks.len(), 3); // 2 Data + End
    }

    #[test]
    fn test_stream_stats() {
        let chunks = vec![
            HttpChunk::Headers("Content-Type: text/plain\r\n".as_bytes().to_vec()),
            HttpChunk::HeadersEnd,
            HttpChunk::Data("Hello".as_bytes().to_vec()),
            HttpChunk::Data("World".as_bytes().to_vec()),
            HttpChunk::End,
        ];
        
        let stream = ResponseStream::new(chunks);
        let stats = stream.stats();
        
        assert_eq!(stats.header_chunks, 1);
        assert_eq!(stats.body_chunks, 2);
        assert_eq!(stats.total_bytes, 35); // "Content-Type: text/plain\r\n" + "Hello" + "World"
        assert!(stats.is_complete);
    }
}
```

## File References

- **Implementation Location**: [`packages/client/src/http/response/stream.rs`](../packages/client/src/http/response/stream.rs)
- **Chunk Types**: [`packages/client/src/protocols/types.rs`](../packages/client/src/protocols/types.rs)
- **Usage in Header Collection**: Task 0 implementation
- **Usage in Body Collection**: Task 1 implementation