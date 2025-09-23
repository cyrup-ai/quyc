//! Alt-Svc (Alternative Service) processing and endpoint management
//!
//! This module has been decomposed into logical components:
//! - `header_processing`: Alt-Svc header extraction and parsing
//! - `endpoint_testing`: Endpoint discovery and connection testing
//! - `request_creation`: Alt-Svc request creation and validation

pub mod endpoint_testing;
pub mod header_processing;
pub mod request_creation;

// Re-export main components
pub use endpoint_testing::EndpointTester;
pub use header_processing::HeaderProcessor;
pub use request_creation::RequestCreator;
