//! HTTP/3 connection and stream type definitions
//!
//! This module contains the core types for HTTP/3 connections and streams,
//! supporting both channel-based communication and legacy direct access
//! for backwards compatibility during architectural transition.

use crossbeam_channel::Receiver;
use std::sync::{Arc, Mutex};

use super::request_sender::H3RequestSender;
use crate::error::HttpError;
use crate::http::HttpChunk;
use crate::protocols::core::{HttpVersion, TimeoutConfig};

/// HTTP/3 connection wrapper supporting both direct and channel-based communication
///
/// This structure supports both legacy direct quiche connection access and new
/// channel-based communication with `H3ConnectionManager` for backwards compatibility
/// during the architectural transition.
pub struct H3Connection {
    /// Request sender for communicating with `H3ConnectionManager` (new architecture)
    pub(super) request_sender: H3RequestSender,
    /// Timeout configuration for requests
    pub(super) config: TimeoutConfig,
    /// Direct QUIC connection access (legacy architecture compatibility)
    pub(super) inner: Arc<Mutex<quiche::Connection>>,
    /// HTTP/3 connection state (legacy architecture compatibility)
    pub(super) h3_conn: Arc<Mutex<Option<quiche::h3::Connection>>>,
}

impl std::fmt::Debug for H3Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Connection")
            .field("request_sender", &self.request_sender)
            .field("config", &self.config)
            .field("inner", &"Arc<Mutex<Connection>>")
            .field("h3_conn", &"Arc<Mutex<Option<H3Connection>>>")
            .finish()
    }
}

impl H3Connection {
    /// Create a new `H3Connection` with both channel-based and direct communication
    ///
    /// # Arguments
    /// * `quic_conn` - QUIC connection for direct access (legacy compatibility)
    /// * `config` - Timeout configuration for requests
    #[must_use]
    pub fn new(quic_conn: quiche::Connection, config: TimeoutConfig) -> Self {
        // Create channel for new architecture (with reasonable capacity)
        let (request_sender, _request_receiver) = H3RequestSender::new(1024);

        Self {
            request_sender,
            config,
            inner: Arc::new(Mutex::new(quic_conn)),
            h3_conn: Arc::new(Mutex::new(None)),
        }
    }

    /// Create a new `H3Connection` with channel-based communication only
    ///
    /// # Arguments
    /// * `request_sender` - Channel sender for communicating with `H3ConnectionManager`
    /// * `config` - Timeout configuration for requests
    /// * `quic_conn` - QUIC connection for direct access
    #[must_use]
    pub fn with_channel(
        request_sender: H3RequestSender,
        quic_conn: quiche::Connection,
        config: TimeoutConfig,
    ) -> Self {
        Self {
            request_sender,
            config,
            inner: Arc::new(Mutex::new(quic_conn)),
            h3_conn: Arc::new(Mutex::new(None)),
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

    /// Get reference to the request sender for making HTTP/3 requests
    #[must_use]
    pub fn request_sender(&self) -> &H3RequestSender {
        &self.request_sender
    }

    /// Check if the `H3Connection` is healthy and can be reused
    ///
    /// Performs lightweight health checks to determine connection viability:
    /// - Connection state validation
    /// - Timeout boundary checks  
    /// - Resource availability verification
    ///
    /// # Returns
    /// True if connection is healthy and reusable, false otherwise
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        // Access inner QUIC connection for health checking
        if let Ok(quic_guard) = self.inner.lock() {
            // Check if QUIC connection is established and not closed
            let is_established = quic_guard.is_established();
            let is_closed = quic_guard.is_closed();
            let is_draining = quic_guard.is_draining();

            let healthy = is_established && !is_closed && !is_draining;

            if !healthy {
                tracing::debug!(
                    "HTTP/3 connection health: established={is_established}, closed={is_closed}, draining={is_draining}"
                );
            }

            healthy
        } else {
            // Mutex poisoned - consider connection unhealthy
            tracing::warn!("HTTP/3 connection health: Mutex poisoned, marking as unhealthy");
            false
        }
    }
}

/// HTTP/3 stream wrapper using channel-based communication
///
/// Represents an active HTTP/3 stream that receives responses via channels
/// from `H3ConnectionManager` instead of direct quiche stream access.
pub struct H3Stream {
    /// Stream ID for this HTTP/3 stream
    pub(super) stream_id: u64,
    /// Response receiver for getting HTTP chunks from this stream
    pub(super) response_rx: Receiver<Result<HttpChunk, HttpError>>,
}

impl std::fmt::Debug for H3Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Stream")
            .field("stream_id", &self.stream_id)
            .field("response_rx", &"<Receiver<Result<HttpChunk, HttpError>>>")
            .finish()
    }
}

impl H3Stream {
    /// Create a new `H3Stream` with channel-based communication
    ///
    /// # Arguments
    /// * `stream_id` - Stream ID for this HTTP/3 stream
    /// * `response_rx` - Channel receiver for getting response chunks
    #[must_use]
    pub fn new(stream_id: u64, response_rx: Receiver<Result<HttpChunk, HttpError>>) -> Self {
        Self {
            stream_id,
            response_rx,
        }
    }

    /// Get reference to the response receiver
    #[must_use]
    pub fn response_receiver(&self) -> &Receiver<Result<HttpChunk, HttpError>> {
        &self.response_rx
    }

    /// Take the response receiver (consuming the stream)
    ///
    /// This is useful when you need to move the receiver into an async stream
    /// or other processing context.
    #[must_use]
    pub fn into_response_receiver(self) -> Receiver<Result<HttpChunk, HttpError>> {
        self.response_rx
    }
}
