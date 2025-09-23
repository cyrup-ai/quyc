//! HTTP response types with component-level streaming
//!
//! This module provides the CANONICAL `HttpResponse` implementation where each
//! HTTP component (status, headers, body) is exposed as an individual `AsyncStream`,
//! enabling real-time processing as data arrives from the wire.
//!
//! This module has been decomposed into logical components:
//! - `types`: Core type definitions and data structures
//! - `core`: Main `HttpResponse` implementation methods  
//! - `constructors`: Factory methods for creating responses
//! - `traits`: Trait implementations for streaming support

pub mod constructors;
pub mod core;
pub mod traits;
pub mod types;

// Re-export all public types for backward compatibility
pub use types::*;
