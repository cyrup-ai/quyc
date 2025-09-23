//! HTTP/3 connection module
//!
//! This module provides HTTP/3 connection functionality with logical separation
//! of concerns. Previously a single 1173-line file, now decomposed into focused modules.

pub mod errors;
pub mod types;
pub mod utils;
pub mod connection_ops;
pub mod stream_ops;
pub mod fallback;
pub mod request_handler;
pub mod manager;
pub mod error_mapping;
pub mod request_sender;
pub mod event_processor;
pub mod stream_tracker;

// Re-export public types and functions for backward compatibility
pub use errors::H3Error;
pub use types::{H3Connection, H3Stream};

// Export new channel-based architecture components
pub use manager::H3ConnectionManager;
pub use request_sender::{H3Request, H3RequestSender, H3RequestBuilder, H3RequestSendError};
pub use event_processor::{H3EventProcessor, StreamState};
pub use stream_tracker::{H3StreamTracker, TrackedStreamState, StreamLifecycleState, StreamTrackerStats};

// Only re-export what was originally public from the monolithic file
// Internal utilities and helpers remain private to the module