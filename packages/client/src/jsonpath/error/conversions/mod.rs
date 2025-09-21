//! Type conversions and compatibility implementations for `JSONPath` errors
//!
//! Provides From trait implementations for converting external error types
//! into `JsonPathError` variants, along with helper traits and utilities.

#![allow(dead_code)]

mod helper_traits;
mod helpers;
mod result_extensions;
mod std_conversions;

// Re-export all conversion functionality for public API compatibility
pub use helpers::IntoJsonPathError;
pub use result_extensions::JsonPathResultExt;

