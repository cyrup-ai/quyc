//! H3 Request Processor core implementation
//!
//! Contains the main `H3RequestProcessor` struct, constructor, and `process_request` method.
//! This module provides the entry point for HTTP/3 request processing.

use std::net::{SocketAddr, UdpSocket};

use http::{HeaderMap, Method};
use ystream::{AsyncStreamSender, emit, prelude::MessageChunk};

use super::body_preparation::BodyPreparation;
use super::response::ResponseProcessor;
use crate::http::response::{HttpBodyChunk, HttpHeader};
use crate::protocols::strategy::H3Config;

/// H3 Request Processor
///
/// Handles sending HTTP/3 requests and processing responses with compression support
pub struct H3RequestProcessor {
    /// Detected compression algorithm for response decompression
    pub(super) compression_algorithm: Option<crate::http::headers::CompressionAlgorithm>,
    /// Configuration for compression handling
    pub(super) config: Option<H3Config>,
    /// Client statistics for metrics recording
    pub(super) stats: Option<std::sync::Arc<crate::client::core::ClientStats>>,
    /// Byte offset counter for progress tracking
    pub(super) bytes_received: std::sync::atomic::AtomicU64,
}

impl Default for H3RequestProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl H3RequestProcessor {
    /// Create new request processor
    #[must_use]
    pub fn new() -> Self {
        Self {
            compression_algorithm: None,
            config: None,
            stats: None,
            bytes_received: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Process HTTP/3 request and response
    #[allow(clippy::too_many_arguments)]
    pub fn process_request(
        &mut self,
        quic_conn: &mut quiche::Connection,
        h3_conn: &mut quiche::h3::Connection,
        socket: &UdpSocket,
        _server_addr: SocketAddr,
        local_addr: SocketAddr,
        method: &Method,
        scheme: &str,
        host: &str,
        path: &str,
        _headers: HeaderMap,
        body_data: Option<crate::http::request::RequestBody>,
        config: &H3Config,
        stats: std::sync::Arc<crate::client::core::ClientStats>,
        headers_tx: AsyncStreamSender<HttpHeader, 256>,
        body_tx: AsyncStreamSender<HttpBodyChunk, 1024>,
        _trailers_tx: AsyncStreamSender<HttpHeader, 64>,
    ) {
        // Store config and stats for compression handling
        self.config = Some(config.clone());
        self.stats = Some(stats);

        // Build H3 headers
        let h3_headers = vec![
            quiche::h3::Header::new(b":method", method.as_str().as_bytes()),
            quiche::h3::Header::new(b":scheme", scheme.as_bytes()),
            quiche::h3::Header::new(b":authority", host.as_bytes()),
            quiche::h3::Header::new(b":path", path.as_bytes()),
        ];

        // Send request headers
        let stream_id = match h3_conn.send_request(quic_conn, &h3_headers, body_data.is_none()) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    error = %e,
                    method = %method,
                    path = %path,
                    "Failed to send HTTP/3 request headers"
                );
                emit!(
                    body_tx,
                    HttpBodyChunk::bad_chunk(format!("Failed to send H3 request: {e}"))
                );
                return;
            }
        };

        // Send body if present
        if let Some(body_data) = body_data {
            match self.prepare_request_body(body_data, config, &body_tx) {
                Ok(body_bytes) => {
                    if let Err(e) = h3_conn.send_body(quic_conn, stream_id, &body_bytes, true) {
                        tracing::error!(
                            target: "quyc::protocols::h3",
                            error = %e,
                            stream_id = stream_id,
                            body_len = body_bytes.len(),
                            "Failed to send HTTP/3 request body"
                        );
                    }
                }
                Err(e) => {
                    tracing::error!(
                        target: "quyc::protocols::h3",
                        error = %e,
                        "Failed to prepare request body for H3 transmission"
                    );
                    emit!(
                        body_tx,
                        HttpBodyChunk::bad_chunk(format!("Request body preparation failed: {e}"))
                    );
                    return;
                }
            }
        }

        // Process response
        self.process_response(quic_conn, h3_conn, socket, local_addr, headers_tx, body_tx);
    }
}
