//! HTTP method implementations
//!
//! Terminal methods for executing HTTP requests (GET, POST, PUT, PATCH, DELETE)
//! with appropriate request configurations and response streaming.
//!
//! This module is organized by builder state:
//! - `body_not_set` - Methods for requests without bodies (GET, DELETE, `download_file`)
//! - `body_set` - Methods for requests with bodies (POST, PUT, PATCH)  
//! - `jsonpath_streaming` - Methods with `JSONPath` streaming support

mod body_not_set;
mod body_set;
mod jsonpath_streaming;

// Re-export everything from the submodules for backward compatibility
pub use body_not_set::*;

