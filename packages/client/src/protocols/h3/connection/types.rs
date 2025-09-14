//! HTTP/3 connection and stream type definitions
//!
//! This module contains the core types for HTTP/3 connections and streams,
//! including their Debug implementations and basic constructors.

use std::sync::Arc;

use crate::protocols::core::{HttpVersion, TimeoutConfig};

/// HTTP/3 connection wrapper that integrates quiche with ystream
pub struct H3Connection {
    pub(super) inner: Arc<std::sync::Mutex<quiche::Connection>>,
    pub(super) h3_conn: Arc<std::sync::Mutex<Option<quiche::h3::Connection>>>,
    pub(super) config: TimeoutConfig,
}

impl std::fmt::Debug for H3Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Connection")
            .field("inner", &"<quiche::Connection>")
            .field("h3_conn", &"<quiche::h3::Connection>")
            .field("config", &self.config)
            .finish()
    }
}

impl H3Connection {
    /// Create a new `H3Connection` from quiche connection
    #[must_use] 
    pub fn new(connection: quiche::Connection, config: TimeoutConfig) -> Self {
        Self {
            inner: Arc::new(std::sync::Mutex::new(connection)),
            h3_conn: Arc::new(std::sync::Mutex::new(None)),
            config,
        }
    }

    /// Get the HTTP version
    #[must_use] 
    pub fn version(&self) -> HttpVersion {
        HttpVersion::Http3
    }

    /// Get the timeout configuration
    #[must_use] 
    pub fn config(&self) -> &TimeoutConfig {
        &self.config
    }
}

/// HTTP/3 stream wrapper that bridges quiche streams to `AsyncStream`
pub struct H3Stream {
    pub(super) stream_id: u64,
    pub(super) connection: Arc<std::sync::Mutex<quiche::Connection>>,
}

impl std::fmt::Debug for H3Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Stream")
            .field("stream_id", &self.stream_id)
            .field("connection", &"<Arc<Mutex<quiche::Connection>>>")
            .finish()
    }
}

impl H3Stream {
    /// Create a new `H3Stream` from quiche connection and stream ID
    pub fn new(stream_id: u64, connection: Arc<std::sync::Mutex<quiche::Connection>>) -> Self {
        Self {
            stream_id,
            connection,
        }
    }
}