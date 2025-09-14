//! HTTP/3 connection module
//!
//! This module provides HTTP/3 connection functionality with logical separation
//! of concerns. Previously a single 1173-line file, now decomposed into focused modules.

pub mod errors;
pub mod types;
pub mod utils;
pub mod connection_ops;
pub mod stream_ops;
pub mod fallback;
pub mod request_handler;

// Re-export public types and functions for backward compatibility
pub use errors::H3Error;
pub use types::{H3Connection, H3Stream};

// Only re-export what was originally public from the monolithic file
// Internal utilities and helpers remain private to the module