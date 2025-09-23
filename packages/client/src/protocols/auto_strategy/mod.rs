//! Auto Protocol Strategy with Fallback Support
//!
//! Automatically selects the best protocol and falls back to alternatives on failure.
//!
//! This module has been decomposed into logical components:
//! - `core`: `AutoStrategy` struct and main execution logic
//! - `connection`: Connection verification and management
//! - `alt_svc`: Alt-Svc header processing and endpoint testing
//! - `intelligence`: Protocol intelligence management and tracking
//! - `trait_impls`: `ProtocolStrategy` trait and additional method implementations

pub mod alt_svc;
pub mod connection;
pub mod core;
pub mod intelligence;
pub mod trait_impls;

// Re-export the main AutoStrategy struct and its public API
pub use core::AutoStrategy;
