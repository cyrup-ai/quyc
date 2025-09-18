//! Fluent AI HTTP3 Public API
//!
//! Zero-allocation HTTP/3 client with fluent builder pattern and streaming-first architecture.
//! All HTTP operations return streams by default, with `.collect()` available for traditional usage.

#![deny(unsafe_code)]
#![warn(clippy::all, clippy::pedantic)]

pub mod builder;

// Re-export all public API components
pub use builder::*;

// Re-export important types from client package
pub use quyc_client::{
    HttpChunk, HttpClient, HttpError, HttpRequest
};
pub use quyc_client::builder::fluent::DownloadBuilder;

// Re-export download configuration and trait for partitioned downloads
pub use quyc_client::operations::{
    download_config::DownloadConfig,
    into_download::IntoDownload,
};

/// Error chunk for `MessageChunk` pattern compatibility
#[derive(Debug, Clone)]
pub struct BadChunk {
    pub error: String,
}

impl BadChunk {
    #[must_use] 
    pub fn new(error: String) -> Self {
        Self { error }
    }
}



// Main builder type alias for convenience
pub use builder::core::QuycBuilder;

/// Main Quyc entry point providing static builder methods
pub struct Quyc;

impl Quyc {
    /// Create a new JSON HTTP builder
    /// 
    /// Shorthand for `QuycBuilder::json()`
    #[must_use] 
    pub fn json() -> QuycBuilder {
        QuycBuilder::json()
    }



    /// Create a new form-urlencoded HTTP builder
    /// 
    /// Shorthand for `QuycBuilder::form_urlencoded()`
    #[must_use] 
    pub fn form_urlencoded() -> QuycBuilder {
        QuycBuilder::form_urlencoded()
    }

    /// Create a new HTTP builder with custom client
    /// 
    /// # Arguments
    /// * `client` - Custom `HttpClient` instance
    /// 
    /// # Returns
    /// `QuycBuilder` for method chaining
    #[must_use] 
    pub fn with_client(client: &HttpClient) -> QuycBuilder {
        QuycBuilder::new(client)
    }
}

/// Create a new JSON HTTP builder
/// 
/// Shorthand for `QuycBuilder::json()`
#[must_use] 
pub fn json() -> QuycBuilder {
    QuycBuilder::json()
}

/// Create a new form-urlencoded HTTP builder
/// 
/// Shorthand for `QuycBuilder::form_urlencoded()`
#[must_use] 
pub fn form() -> QuycBuilder {
    QuycBuilder::form_urlencoded()
}

/// Create a new HTTP builder with custom client
/// 
/// # Arguments
/// * `client` - Custom `HttpClient` instance
/// 
/// # Returns
/// `QuycBuilder` for method chaining
#[must_use] 
pub fn with_client(client: &HttpClient) -> QuycBuilder {
    QuycBuilder::new(client)
}