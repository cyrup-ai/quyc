//! `HttpResponse` constructor methods
//!
//! This module contains factory methods for creating `HttpResponse` instances
//! from various sources like cache entries, HTTP/2, HTTP/3, and error states.

use std::sync::atomic::AtomicU16;
use std::sync::RwLock;
use std::time::Instant;

use bytes::Bytes;
use ystream::AsyncStream;
use http::{HeaderMap, HeaderValue, StatusCode, Version};

use super::types::{HttpResponse, HttpHeader, HttpBodyChunk};

impl HttpResponse {
    /// Create an empty response (used for errors)
    #[must_use] 
    pub fn empty() -> Self {
        // Create proper AsyncStreams using channel factory method
        let (_, headers_stream) = AsyncStream::channel();
        let (_, body_stream) = AsyncStream::channel();
        let (_, trailers_stream) = AsyncStream::channel();

        Self {
            status: AtomicU16::new(0),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version: Version::HTTP_11,
            stream_id: 0,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source: super::types::ResponseSource::Error("Empty response".to_string()),
        }
    }

    /// Create `HttpResponse` from cached entry
    /// 


    /// Create `HttpResponse` from HTTP/2 response
    #[must_use] 
    pub fn from_http2_response(
        status: StatusCode,
        headers: &HeaderMap,
        body_stream: AsyncStream<HttpBodyChunk, 1024>,
        trailers_stream: AsyncStream<HttpHeader, 64>,
        stream_id: u64,
    ) -> Self {
        // Create channels for headers only
        let (headers_sender, headers_stream) = AsyncStream::channel();

        // Emit headers immediately
        for (name, value) in headers {
            let http_header = HttpHeader {
                name: name.clone(),
                value: value.clone(),
                timestamp: Instant::now(),
            };
            // Intentionally ignore send result - channel may be closed if receiver dropped
            drop(headers_sender.send(http_header));
        }

        Self {
            status: AtomicU16::new(status.as_u16()),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version: Version::HTTP_2,
            stream_id,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source: super::types::ResponseSource::Stream(Box::new(std::iter::empty())),
        }
    }

    /// Create `HttpResponse` from HTTP/3 response
    #[must_use] 
    pub fn from_http3_response(
        status: StatusCode,
        headers: &HeaderMap,
        body_stream: AsyncStream<HttpBodyChunk, 1024>,
        trailers_stream: AsyncStream<HttpHeader, 64>,
        stream_id: u64,
    ) -> Self {
        // Create channels for headers only
        let (headers_sender, headers_stream) = AsyncStream::channel();

        // Emit headers immediately
        for (name, value) in headers {
            let http_header = HttpHeader {
                name: name.clone(),
                value: value.clone(),
                timestamp: Instant::now(),
            };
            // Intentionally ignore send result - channel may be closed if receiver dropped
            drop(headers_sender.send(http_header));
        }

        Self {
            status: AtomicU16::new(status.as_u16()),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version: Version::HTTP_3,
            stream_id,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source: super::types::ResponseSource::Stream(Box::new(std::iter::empty())),
        }
    }

    /// Create error `HttpResponse`
    #[must_use] 
    pub fn error(status_code: StatusCode, message: String) -> Self {
        // Create channels
        let (headers_sender, headers_stream) = AsyncStream::channel();
        let (body_sender, body_stream) = AsyncStream::channel();
        let (_, trailers_stream) = AsyncStream::channel();

        // Emit content-type header
        let content_type_header = HttpHeader {
            name: http::header::CONTENT_TYPE,
            value: HeaderValue::from_static("text/plain"),
            timestamp: Instant::now(),
        };
        // Intentionally ignore send result - error response setup
        drop(headers_sender.send(content_type_header));

        // Clone message for response_source before moving it
        let message_for_source = message.clone();
        
        // Emit error message as body
        let error_chunk = HttpBodyChunk::new(
            Bytes::from(message), 
            0, 
            true
        );
        // Intentionally ignore send result - error response setup
        drop(body_sender.send(error_chunk));

        Self {
            status: AtomicU16::new(status_code.as_u16()),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version: Version::HTTP_11,
            stream_id: 0,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source: super::types::ResponseSource::Error(message_for_source),
        }
    }
}