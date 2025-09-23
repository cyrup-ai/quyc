//! H3 Request Processing
//!
//! This module handles HTTP/3 request sending and response processing including body handling,
//! multipart forms, streaming, and response parsing.
//!
//! This module has been decomposed into logical components:
//! - `core`: Main `H3RequestProcessor` struct and `process_request` method
//! - `body_preparation`: Request body handling with compression support
//! - `response`: Response headers/body processing and QUIC I/O
//! - `multipart`: Multipart form handling with security limits
//! - `compression`: Compression algorithm selection and configuration

pub mod body_preparation;
pub mod compression;
pub mod core;
pub mod multipart;
pub mod response;

// Re-export the main processor for backward compatibility
pub use core::H3RequestProcessor;

// Re-export traits for external access
pub use body_preparation::BodyPreparation;
