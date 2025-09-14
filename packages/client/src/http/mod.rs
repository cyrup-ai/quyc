//! HTTP utilities and helpers
//!
//! This module provides HTTP-specific utilities including header management,
//! URL processing, escape utilities, request types, response types, conversions,
//! and other HTTP protocol-related functionality.

pub mod compression;
pub mod conversions;
pub mod escape;
pub mod headers;
pub mod into_url;
pub mod request;
pub mod resolver;
pub mod response;
pub mod url;

pub use compression::*;
pub use conversions::*;
pub use escape::*;
pub use headers::*;
pub use into_url::*;
// Re-export main types from request module
pub use request::{HttpRequest, HttpRequestBuilder, RequestBody, RequestAuth, MultipartField, MultipartValue};
pub use request::{create_safe_url, SAFE_FALLBACK_URL};
pub use response::*;
pub use url::*;
