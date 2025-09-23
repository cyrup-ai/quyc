//! HTTP request types and builders
//!
//! This module provides the CANONICAL `HttpRequest` implementation that consolidates
//! all previous Request variants into a single, comprehensive request type.
//!
//! This module has been decomposed into logical components:
//! - `types`: Core type definitions and data structures
//! - `url_utils`: URL safety utilities and fallback mechanisms
//! - `builder`: Request builder pattern implementation
//! - `factory`: Static factory methods for request creation
//! - `getters`: Property accessor methods
//! - `setters`: Builder methods and configuration setters
//! - `utils`: Utility methods for request analysis

pub mod builder;
pub mod factory;
pub mod getters;
pub mod setters;
pub mod types;
pub mod url_utils;
pub mod utils;

// Re-export all public types for backward compatibility
pub use builder::HttpRequestBuilder;
pub use types::*;
pub use url_utils::{SAFE_FALLBACK_URL, create_safe_url};
