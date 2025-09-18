//! Core `QuycBuilder` structures and base functionality
//!
//! Contains the main `QuycBuilder` struct, state types, and foundational methods
//! for building HTTP requests with zero allocation and elegant fluent interface.
//!
//! This module has been decomposed into logical components:
//! - `types`: `ContentType` enum, state markers, and type aliases  
//! - `builder`: `QuycBuilder` struct and generic methods
//! - `constructors`: Constructor methods with complex URL fallback logic

pub mod types;
pub mod builder;  
pub mod constructors;

// Re-export all public types for backward compatibility
pub use types::*;
pub use builder::*;
