//! Core types and state markers for `QuycBuilder`
//!
//! Contains type definitions, enums, and state markers used throughout
//! the fluent API for building HTTP requests.

use std::sync::Arc;

// Re-export types from the client package
pub use quyc_client::{HttpChunk, HttpClient, HttpError, HttpRequest};

/// Type alias for HTTP chunk handler to reduce complexity
pub type HttpChunkHandler =
    Arc<dyn Fn(Result<HttpChunk, HttpError>) -> HttpChunk + Send + Sync + 'static>;

/// Content type enumeration for elegant API
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    /// application/json content type
    ApplicationJson,
    /// application/x-www-form-urlencoded content type
    ApplicationFormUrlEncoded,
    /// application/octet-stream content type
    ApplicationOctetStream,
    /// text/plain content type
    TextPlain,
    /// text/html content type
    TextHtml,
    /// multipart/form-data content type
    MultipartFormData,
}

impl ContentType {
    /// Convert content type to string representation
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ContentType::ApplicationJson => "application/json",
            ContentType::ApplicationFormUrlEncoded => "application/x-www-form-urlencoded",
            ContentType::ApplicationOctetStream => "application/octet-stream",
            ContentType::TextPlain => "text/plain",
            ContentType::TextHtml => "text/html",
            ContentType::MultipartFormData => "multipart/form-data",
        }
    }
}

impl From<&str> for ContentType {
    fn from(s: &str) -> Self {
        match s {
            "application/x-www-form-urlencoded" => ContentType::ApplicationFormUrlEncoded,
            "application/octet-stream" => ContentType::ApplicationOctetStream,
            "text/plain" => ContentType::TextPlain,
            "text/html" => ContentType::TextHtml,
            "multipart/form-data" => ContentType::MultipartFormData,
            _ => ContentType::ApplicationJson, // Default fallback (includes application/json and unknown types)
        }
    }
}

/// State marker indicating no body has been set
#[derive(Debug, Clone, Copy)]
pub struct BodyNotSet;

/// State marker indicating a body has been set
#[derive(Debug, Clone, Copy)]
pub struct BodySet;

/// `JSONPath` streaming configuration state
///
/// This state indicates the builder is configured for `JSONPath` streaming,
/// where responses will be processed to extract matching JSON objects.
#[derive(Debug, Clone)]
pub struct JsonPathStreaming {
    /// `JSONPath` expression for filtering JSON array responses
    pub jsonpath_expr: String,
}
