//! Domain protocol intelligence cache
//!
//! Per-domain protocol capability tracking with lock-free atomic operations.
//! Maintains hot cache of domains and their supported protocols ensuring we never
//! try the incorrect protocol twice for a domain.
//!
//! This module has been decomposed into logical components:
//! - `types`: Core type definitions and data structures
//! - `utils`: Utility functions and helper implementations
//! - `atomic_support`: Atomic protocol support tracking operations
//! - `alt_svc`: Alt-Svc endpoint parsing and management
//! - `domain_capabilities`: Per-domain protocol management
//! - `intelligence_cache`: Main intelligence cache operations

pub mod alt_svc;
pub mod atomic_support;
pub mod domain_capabilities;
pub mod intelligence_cache;
pub mod types;
pub mod utils;

// Re-export all public types for backward compatibility
pub use types::*;
