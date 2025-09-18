//! HTTP Operation Modules
//!
//! This module provides focused implementations for each HTTP verb (GET, POST, PUT, DELETE, PATCH, DOWNLOAD)
//! with proper separation of concerns and blazing-fast performance.

use http::Method;

// Public exports for new download functionality
pub use download_config::DownloadConfig;
pub use partition_types::{PartitionChunk, PartitionState, ByteRange, PartitionStatus};
pub use into_download::IntoDownload;

// Re-exports for operation modules
pub mod delete;
pub mod download;
pub mod download_config;
pub mod download_metadata;
pub mod fallback_downloader;
pub mod get;
pub mod integrity_checker;
pub mod into_download;
pub mod part_assembler;
pub mod partition_downloader;
pub mod partition_manager;
pub mod partition_retry;
pub mod partition_types;
pub mod partitioned_download;
pub mod partitioned_stream;
pub mod patch;
pub mod post;
pub mod progress_tracker;
pub mod put;
pub mod range_detector;
pub mod resume_detector;
pub mod resume_validator;
pub mod streaming_assembler;

/// Base trait for all HTTP operations providing common functionality.
pub trait HttpOperation {
    /// The type of stream this operation produces.
    type Output;

    /// Execute the HTTP operation and return a stream of results.
    fn execute(&self) -> Self::Output;

    /// Get the HTTP method for this operation.
    fn method(&self) -> Method;

    /// Get the target URL for this operation.
    fn url(&self) -> &str;
}
