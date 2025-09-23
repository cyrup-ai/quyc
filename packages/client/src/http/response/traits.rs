//! Trait implementations for HTTP response types
//!
//! This module contains all trait implementations for `HttpResponse` and related types,
//! including `MessageChunk` implementations and Default traits.

use std::sync::RwLock;
use std::sync::atomic::AtomicU16;
use std::time::Instant;

use bytes::Bytes;
use http::{HeaderName, HeaderValue, StatusCode, Version};
use ystream::AsyncStream;

use super::types::{HttpBodyChunk, HttpChunk, HttpHeader, HttpResponse, HttpStatus};

impl ystream::prelude::MessageChunk for HttpResponse {
    fn bad_chunk(_error: String) -> Self {
        let (_, headers_stream) = AsyncStream::channel();
        let (_, body_stream) = AsyncStream::channel();
        let (_, trailers_stream) = AsyncStream::channel();

        Self {
            status: AtomicU16::new(StatusCode::INTERNAL_SERVER_ERROR.as_u16()),
            headers_internal: headers_stream,
            body_internal: body_stream,
            trailers_internal: trailers_stream,
            version: Version::HTTP_11,
            stream_id: 0,
            cached_etag: once_cell::sync::OnceCell::new(),
            cached_last_modified: once_cell::sync::OnceCell::new(),
            cached_headers: RwLock::new(None),
            response_source: super::types::ResponseSource::Error("Default response".to_string()),
        }
    }

    fn is_error(&self) -> bool {
        self.status_code()
            .is_some_and(|s| s.is_client_error() || s.is_server_error())
    }

    fn error(&self) -> Option<&str> {
        if self.is_error() {
            let status_code =
                StatusCode::from_u16(self.status.load(std::sync::atomic::Ordering::Relaxed))
                    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            Some(status_code.canonical_reason().unwrap_or("Unknown Error"))
        } else {
            None
        }
    }
}

impl Default for HttpResponse {
    fn default() -> Self {
        Self::empty()
    }
}

impl ystream::prelude::MessageChunk for HttpStatus {
    fn bad_chunk(error: String) -> Self {
        Self {
            code: StatusCode::INTERNAL_SERVER_ERROR,
            reason: error,
            version: Version::HTTP_11,
            timestamp: Instant::now(),
        }
    }

    fn is_error(&self) -> bool {
        self.code.is_server_error() || self.code.is_client_error()
    }

    fn error(&self) -> Option<&str> {
        if self.is_error() {
            Some(&self.reason)
        } else {
            None
        }
    }
}

impl Default for HttpStatus {
    fn default() -> Self {
        Self {
            code: StatusCode::OK,
            reason: "OK".to_string(),
            version: Version::HTTP_11,
            timestamp: Instant::now(),
        }
    }
}

impl ystream::prelude::MessageChunk for HttpHeader {
    fn bad_chunk(error: String) -> Self {
        Self {
            name: HeaderName::from_static("x-error"),
            value: HeaderValue::from_str(&error)
                .unwrap_or_else(|_| HeaderValue::from_static("invalid")),
            timestamp: Instant::now(),
        }
    }

    fn is_error(&self) -> bool {
        self.name == "x-error"
    }

    fn error(&self) -> Option<&str> {
        if self.is_error() {
            self.value.to_str().ok()
        } else {
            None
        }
    }
}

impl Default for HttpHeader {
    fn default() -> Self {
        Self {
            name: HeaderName::from_static("content-length"),
            value: HeaderValue::from_static("0"),
            timestamp: Instant::now(),
        }
    }
}

impl ystream::prelude::MessageChunk for HttpBodyChunk {
    fn bad_chunk(error: String) -> Self {
        Self {
            data: Bytes::from(error),
            offset: 0,
            is_final: true,
            timestamp: Instant::now(),
        }
    }

    fn is_error(&self) -> bool {
        false // Body chunks don't represent errors by themselves
    }

    fn error(&self) -> Option<&str> {
        None
    }
}

impl Default for HttpBodyChunk {
    fn default() -> Self {
        Self {
            data: Bytes::new(),
            offset: 0,
            is_final: false,
            timestamp: Instant::now(),
        }
    }
}

impl ystream::prelude::MessageChunk for HttpChunk {
    fn bad_chunk(error: String) -> Self {
        HttpChunk::Error(error)
    }

    fn is_error(&self) -> bool {
        matches!(self, HttpChunk::Error(_))
    }

    fn error(&self) -> Option<&str> {
        match self {
            HttpChunk::Error(msg) => Some(msg),
            _ => None,
        }
    }
}

use super::types::HttpDownloadChunk;

impl ystream::prelude::MessageChunk for HttpDownloadChunk {
    fn bad_chunk(error: String) -> Self {
        HttpDownloadChunk::Error { message: error }
    }

    fn is_error(&self) -> bool {
        matches!(self, HttpDownloadChunk::Error { .. })
    }

    fn error(&self) -> Option<&str> {
        match self {
            HttpDownloadChunk::Error { message } => Some(message),
            _ => None,
        }
    }
}
