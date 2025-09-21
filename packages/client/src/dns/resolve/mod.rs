//! DNS resolution module for HTTP3 client
//!
//! Provides zero-allocation DNS resolution with streaming architecture,
//! caching, timeout handling, and address preference sorting.
//!
//! This module implements RFC-compliant DNS resolution using the ystream
//! streaming architecture with error-as-data patterns.

pub mod resolvers;
pub mod traits;
pub mod types;
pub mod utilities;

// Re-export core types and traits for public API
pub use resolvers::{DynResolver, GaiResolver};
pub use traits::Resolve;
// Legacy compatibility exports to maintain existing API
pub use types::{Addrs, DnsResult, Name, Resolving, HyperName};
// Export utilities for testing (already available as module)


