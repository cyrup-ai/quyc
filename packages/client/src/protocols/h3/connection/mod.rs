//! HTTP/3 connection module
//!
//! This module provides HTTP/3 connection functionality with logical separation
//! of concerns. Previously a single 1173-line file, now decomposed into focused modules.

pub mod connection_ops;
pub mod error_mapping;
pub mod errors;
pub mod event_processor;
pub mod fallback;
pub mod manager;
pub mod request_handler;
pub mod request_sender;
pub mod stream_ops;
pub mod stream_tracker;
pub mod types;
pub mod utils;

// Re-export public types and functions for backward compatibility
pub use errors::H3Error;
pub use types::{H3Connection, H3Stream};

// Export new channel-based architecture components
pub use event_processor::{H3EventProcessor, StreamState};
pub use manager::H3ConnectionManager;
pub use request_sender::{H3Request, H3RequestBuilder, H3RequestSendError, H3RequestSender};
pub use stream_tracker::{
    H3StreamTracker, StreamLifecycleState, StreamTrackerStats, TrackedStreamState,
};

// Only re-export what was originally public from the monolithic file
// Internal utilities and helpers remain private to the module
