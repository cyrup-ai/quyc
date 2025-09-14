//! Core HTTP request types and data structures
//!
//! This module defines the primary data types used for HTTP requests including
//! the main `HttpRequest` struct, request body types, authentication methods,
//! and multipart form handling.

use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use ystream::prelude::*;
use http::{HeaderMap, Method, Version};
use url::Url;

use crate::prelude::*;

/// HTTP request structure with comprehensive functionality
///
/// This is the CANONICAL `HttpRequest` implementation that consolidates all
/// previous Request variants into a single, feature-complete request type.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct HttpRequest {
    pub(super) method: Method,
    pub(super) url: Url,
    pub(super) headers: HeaderMap,
    pub(super) body: Option<RequestBody>,
    pub(super) timeout: Option<Duration>,
    pub(super) retry_attempts: Option<u32>,
    pub(super) version: Version,

    /// Stream ID for HTTP/2 and HTTP/3 multiplexing
    pub stream_id: Option<u64>,

    /// Request configuration
    pub cors: bool,
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub compress: bool,

    /// Authentication
    pub auth: Option<RequestAuth>,

    /// Caching
    pub cache_control: Option<String>,
    pub etag: Option<String>,

    /// Request metadata
    pub user_agent: Option<String>,
    pub referer: Option<String>,

    /// Protocol-specific options
    pub h2_prior_knowledge: bool,
    pub h3_alt_svc: bool,

    /// Internal error state for deferred error handling
    pub(super) error: Option<String>,
}

/// Request body types
pub enum RequestBody {
    /// Raw bytes
    Bytes(Bytes),
    /// Text content
    Text(String),
    /// JSON data
    Json(serde_json::Value),
    /// Form data
    Form(HashMap<String, String>),
    /// Multipart form data
    Multipart(Vec<MultipartField>),
    /// Streaming body
    Stream(AsyncStream<HttpChunk, 1024>),
}

impl std::fmt::Debug for RequestBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RequestBody::Bytes(bytes) => f
                .debug_tuple("Bytes")
                .field(&format!("{} bytes", bytes.len()))
                .finish(),
            RequestBody::Text(text) => f
                .debug_tuple("Text")
                .field(&format!("{} chars", text.len()))
                .finish(),
            RequestBody::Json(value) => f.debug_tuple("Json").field(value).finish(),
            RequestBody::Form(form) => f.debug_tuple("Form").field(form).finish(),
            RequestBody::Multipart(fields) => f
                .debug_tuple("Multipart")
                .field(&format!("{} fields", fields.len()))
                .finish(),
            RequestBody::Stream(_) => f.debug_tuple("Stream").field(&"<AsyncStream>").finish(),
        }
    }
}

impl Clone for RequestBody {
    fn clone(&self) -> Self {
        match self {
            RequestBody::Bytes(bytes) => RequestBody::Bytes(bytes.clone()),
            RequestBody::Text(text) => RequestBody::Text(text.clone()),
            RequestBody::Json(value) => RequestBody::Json(value.clone()),
            RequestBody::Form(form) => RequestBody::Form(form.clone()),
            RequestBody::Multipart(fields) => RequestBody::Multipart(fields.clone()),
            RequestBody::Stream(_) => RequestBody::Bytes(bytes::Bytes::new()), // Convert to empty bytes instead of panic
        }
    }
}

impl RequestBody {
    /// Get the length of the body in bytes
    pub fn len(&self) -> usize {
        match self {
            RequestBody::Bytes(bytes) => bytes.len(),
            RequestBody::Text(text) => text.len(),
            RequestBody::Json(json) => serde_json::to_vec(json).map(|v| v.len()).unwrap_or(0),
            RequestBody::Form(form) => serde_urlencoded::to_string(form)
                .map(|s| s.len())
                .unwrap_or(0),
            RequestBody::Multipart(fields) => Self::calculate_multipart_size(fields),
            RequestBody::Stream(_) => 0,    // Streaming body size is unknown
        }
    }

    /// Calculate multipart form body size without building the actual body
    fn calculate_multipart_size(fields: &[MultipartField]) -> usize {
        // Fixed boundary format: "----formdata-fluent-" + 16 hex chars = 36 chars
        let boundary_len = 36;
        let mut total_size = 0;
        
        for field in fields {
            // Boundary separator: "--{boundary}\r\n"
            total_size += 2 + boundary_len + 2; // "--" + boundary + "\r\n"
            
            // Content-Disposition header variations
            match (&field.filename, &field.content_type) {
                (Some(filename), Some(content_type)) => {
                    // Content-Disposition: form-data; name="{name}"; filename="{filename}"\r\n
                    total_size += 54 + field.name.len() + filename.len(); // Fixed: was 64, now 54
                    // Content-Type: {content_type}\r\n\r\n
                    total_size += 16 + content_type.len(); // "Content-Type: " + type + "\r\n\r\n"
                }
                (Some(filename), None) => {
                    // Content-Disposition: form-data; name="{name}"; filename="{filename}"\r\n
                    total_size += 54 + field.name.len() + filename.len(); // Fixed: was 64, now 54
                    // Content-Type: application/octet-stream\r\n\r\n
                    total_size += 42; // Fixed: was 40, now 42 ("Content-Type: application/octet-stream\r\n\r\n")
                }
                (None, Some(content_type)) => {
                    // Content-Disposition: form-data; name="{name}"\r\n
                    total_size += 39 + field.name.len(); // Header + field name
                    // Content-Type: {content_type}\r\n\r\n
                    total_size += 16 + content_type.len();
                }
                (None, None) => {
                    // Content-Disposition: form-data; name="{name}"\r\n\r\n
                    total_size += 41 + field.name.len(); // Header + field name + extra \r\n
                }
            }
            
            // Field value
            match &field.value {
                MultipartValue::Text(text) => total_size += text.len(),
                MultipartValue::Bytes(bytes) => total_size += bytes.len(),
            }
            
            // Trailing \r\n after field value
            total_size += 2;
        }
        
        // Final boundary: "--{boundary}--\r\n"
        total_size += 2 + boundary_len + 2 + 2; // "--" + boundary + "--" + "\r\n"
        
        total_size
    }

    /// Check if the body is empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Multipart form field
#[derive(Debug, Clone)]
pub struct MultipartField {
    pub name: String,
    pub value: MultipartValue,
    pub content_type: Option<String>,
    pub filename: Option<String>,
}

/// Multipart field value
#[derive(Debug, Clone)]
pub enum MultipartValue {
    Text(String),
    Bytes(Bytes),
}

impl MultipartField {
    /// Create text field
    #[inline]
    pub fn text<N: Into<String>, V: Into<String>>(name: N, value: V) -> Self {
        Self {
            name: name.into(),
            value: MultipartValue::Text(value.into()),
            content_type: Some("text/plain".to_string()),
            filename: None,
        }
    }

    /// Create file field
    #[inline]
    pub fn file<N: Into<String>, F: Into<String>>(
        name: N,
        filename: F,
        content_type: Option<String>,
        data: Bytes,
    ) -> Self {
        Self {
            name: name.into(),
            value: MultipartValue::Bytes(data),
            content_type,
            filename: Some(filename.into()),
        }
    }
}

/// Authentication methods
#[derive(Debug, Clone)]
pub enum RequestAuth {
    Basic { username: String, password: String },
    Bearer(String),
    ApiKey { key: String, value: String },
    Custom(HeaderMap),
}