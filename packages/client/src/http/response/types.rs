//! HTTP response types and data structures
//!
//! This module contains the core type definitions for HTTP responses,
//! including chunks, status codes, headers, and download progress tracking.

use std::sync::atomic::AtomicU16;
use std::sync::RwLock;
use std::time::Instant;

use bytes::Bytes;
use ystream::AsyncStream;

/// Response source enumeration for header collection
#[derive(Debug)]
pub enum ResponseSource {
    Stream(Box<dyn Iterator<Item = HttpChunk> + Send>),
    Cached { headers: Vec<(String, String)>, body: Vec<u8> },
    Error(String),
}

// Type alias for boxed HttpResponse for use in Result types
/// Boxed `HttpResponse` for use in Result types to reduce memory usage
pub type BoxedHttpResponse = Box<HttpResponse>;
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Version};

/// HTTP response with component-level streaming
///
/// This is the CANONICAL `HttpResponse` implementation that exposes each HTTP
/// component as a separate `AsyncStream`, allowing processing of headers before
/// the body arrives, and enabling constant-memory processing of large responses.
pub struct HttpResponse {
    /// HTTP status code - set once, read many times (atomic, 0 = not yet received)
    pub(super) status: AtomicU16,

    /// Headers stream - internal implementation detail
    pub(super) headers_internal: AsyncStream<HttpHeader, 256>,

    /// Body stream - internal implementation detail
    pub(super) body_internal: AsyncStream<HttpBodyChunk, 1024>,

    /// Trailers stream - internal implementation detail
    pub(super) trailers_internal: AsyncStream<HttpHeader, 64>,

    /// HTTP version used for this response
    pub version: Version,

    /// Stream ID for HTTP/2 and HTTP/3 multiplexing
    pub stream_id: u64,

    /// Atomic cached etag value (set from first frame) 
    pub(super) cached_etag: once_cell::sync::OnceCell<String>,
    
    /// Atomic cached last-modified value (set from first frame)
    pub(super) cached_last_modified: once_cell::sync::OnceCell<String>,
    
    /// Cached headers collected from the stream
    pub(super) cached_headers: RwLock<Option<Vec<HttpHeader>>>,
    
    /// Cached body bytes collected from the stream
    pub(super) cached_body: RwLock<Option<Vec<u8>>>,

    /// Response source for header collection
    pub(super) response_source: ResponseSource,
}

/// HTTP status line
#[derive(Debug, Clone)]
pub struct HttpStatus {
    /// HTTP status code
    pub code: StatusCode,
    
    /// Reason phrase (if available)  
    pub reason: String,
    
    /// HTTP version
    pub version: Version,
    
    /// When the status was received
    pub timestamp: Instant,
}

/// HTTP header with metadata  
#[derive(Debug, Clone)]
pub struct HttpHeader {
    /// Header name
    pub name: HeaderName,
    
    /// Header value
    pub value: HeaderValue,
    
    /// When the header was received
    pub timestamp: Instant,
}

/// Protocol-agnostic HTTP chunk types for streaming responses
///
/// Used throughout the HTTP layer to represent different types of response data
/// as it arrives from the wire. Enables streaming processing without full buffering.
#[derive(Debug, Clone, Default)]
pub enum HttpChunk {
    /// Response headers
    Headers(StatusCode, HeaderMap),

    /// Body data chunk
    Body(Bytes),

    /// Raw data chunk (alias for Body)
    Data(Bytes),

    /// Chunk data (another alias for Body)
    Chunk(Bytes),

    /// Trailing headers
    Trailers(HeaderMap),

    /// Error occurred
    Error(String),

    /// End of stream marker
    #[default]
    End,
}

/// Protocol-agnostic download chunk for file downloads with progress tracking
///
/// Used by `DownloadBuilder` to provide consistent download functionality
/// across all protocols (HTTP/2, HTTP/3, QUIC) via the strategy pattern.
#[derive(Debug, Clone)]
pub enum HttpDownloadChunk {
    /// Data chunk with download progress information
    Data { 
        /// Raw chunk data
        chunk: Vec<u8>, 
        /// Total bytes downloaded so far
        downloaded: u64, 
        /// Total file size if known
        total_size: Option<u64> 
    },
    
    /// Progress update without data (for progress-only notifications)
    Progress { 
        /// Total bytes downloaded so far
        downloaded: u64, 
        /// Total file size if known
        total_size: Option<u64> 
    },
    
    /// Download completed successfully
    Complete,
    
    /// Error occurred during download
    Error { 
        /// Error message
        message: String 
    },
}

impl Default for HttpDownloadChunk {
    fn default() -> Self {
        HttpDownloadChunk::Progress {
            downloaded: 0,
            total_size: None,
        }
    }
}

/// Type alias for download streams - protocol-agnostic download streaming
pub type HttpDownloadStream = AsyncStream<HttpDownloadChunk, 1024>;

/// HTTP body chunk with metadata
#[derive(Debug, Clone)]
pub struct HttpBodyChunk {
    /// Chunk data
    pub data: Bytes,

    /// Offset in the overall body stream
    pub offset: u64,

    /// Whether this is the final chunk
    pub is_final: bool,

    /// Timestamp when chunk was received
    pub timestamp: Instant,
}

impl HttpBodyChunk {
    /// Get the data bytes from this chunk
    pub fn data(&self) -> Option<&[u8]> {
        Some(&self.data)
    }
    
    /// Check if this chunk has an error
    pub fn error(&self) -> Option<&str> {
        None // HttpBodyChunk doesn't carry errors directly
    }

    /// Create a new `HttpBodyChunk`
    pub fn new(data: Bytes, offset: u64, is_final: bool) -> Self {
        Self {
            data,
            offset,
            is_final,
            timestamp: Instant::now(),
        }
    }
}

impl From<HttpBodyChunk> for HttpChunk {
    fn from(chunk: HttpBodyChunk) -> Self {
        HttpChunk::Body(chunk.data)
    }
}

impl HttpChunk {
    /// Get the data bytes from any chunk variant that contains data
    pub fn data(&self) -> Option<&Bytes> {
        match self {
            HttpChunk::Body(data) | HttpChunk::Data(data) | HttpChunk::Chunk(data) => Some(data),
            HttpChunk::Headers(_, _) | HttpChunk::Trailers(_) | HttpChunk::Error(_) | HttpChunk::End => None,
        }
    }
    
    /// Check if this is an error chunk
    pub fn is_error(&self) -> bool {
        matches!(self, HttpChunk::Error(_))
    }
    
    /// Get error message if this is an error chunk
    pub fn error(&self) -> Option<&str> {
        match self {
            HttpChunk::Error(msg) => Some(msg),
            _ => None,
        }
    }
}

impl HttpDownloadChunk {
    /// Get the raw data bytes from this chunk if it's a data chunk
    #[must_use] 
    pub fn data(&self) -> Option<&[u8]> {
        match self {
            HttpDownloadChunk::Data { chunk, .. } => Some(chunk),
            _ => None,
        }
    }
    
    /// Get download progress information (bytes downloaded, total size if known)
    #[must_use] 
    pub fn progress(&self) -> Option<(u64, Option<u64>)> {
        match self {
            HttpDownloadChunk::Data { downloaded, total_size, .. } 
            | HttpDownloadChunk::Progress { downloaded, total_size } => Some((*downloaded, *total_size)),
            _ => None,
        }
    }
    
    /// Check if this is the completion marker
    #[must_use] 
    pub fn is_complete(&self) -> bool {
        matches!(self, HttpDownloadChunk::Complete)
    }
}

impl HttpStatus {
    /// Create a new `HttpStatus`
    #[must_use] 
    pub fn new(code: StatusCode, reason: String, version: Version) -> Self {
        Self {
            code,
            reason,
            version,
            timestamp: Instant::now(),
        }
    }

    /// Create from just a status code (for HTTP/2 and HTTP/3)
    #[must_use] 
    pub fn from_code(code: StatusCode, version: Version) -> Self {
        Self {
            code,
            reason: String::new(),
            version,
            timestamp: Instant::now(),
        }
    }
}

impl HttpHeader {
    /// Create a new `HttpHeader`
    pub fn new(name: HeaderName, value: HeaderValue) -> Self {
        Self {
            name,
            value,
            timestamp: Instant::now(),
        }
    }
}

/// Response stream interface for header processing
pub struct ResponseStream {
    pub chunks: Vec<HttpChunk>,
}

impl ResponseStream {
    /// Peek at header chunks without consuming stream
    pub fn peek_headers(&self) -> impl Iterator<Item = HttpChunk> + '_ {
        self.chunks.iter().take_while(|chunk| {
            matches!(chunk, HttpChunk::Headers(_, _) | HttpChunk::End)
        }).cloned()
    }
}