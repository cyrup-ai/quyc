//! Alt-Svc (Alternative Service) processing and endpoint management
//!
//! This module has been decomposed into logical components:
//! - `header_processing`: Alt-Svc header extraction and parsing
//! - `endpoint_testing`: Endpoint discovery and connection testing
//! - `request_creation`: Alt-Svc request creation and validation

pub mod header_processing;
pub mod endpoint_testing;
pub mod request_creation;

// Re-export main components
pub use header_processing::HeaderProcessor;
pub use endpoint_testing::EndpointTester;
pub use request_creation::RequestCreator;