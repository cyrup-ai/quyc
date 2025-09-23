//! HTTP/3 response processing
//!
//! This module handles HTTP/3 response headers, body data, and QUIC I/O operations
//! with compression support and proper event handling.

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::Ordering;

use bytes::Bytes;
use crossbeam_utils::Backoff;
use http::{HeaderMap, HeaderName, HeaderValue};
use quiche::h3::NameValue;
use ystream::{AsyncStreamSender, emit};

use crate::http::response::{HttpBodyChunk, HttpHeader};
use crate::protocols::core::ProtocolConfig;

/// Trait for response processing functionality
pub(super) trait ResponseProcessor {
    /// Process HTTP/3 response
    fn process_response(
        &mut self,
        quic_conn: &mut quiche::Connection,
        h3_conn: &mut quiche::h3::Connection,
        socket: &UdpSocket,
        local_addr: SocketAddr,
        headers_tx: AsyncStreamSender<HttpHeader, 256>,
        body_tx: AsyncStreamSender<HttpBodyChunk, 1024>,
    );
}

impl ResponseProcessor for super::core::H3RequestProcessor {
    /// Process HTTP/3 response
    fn process_response(
        &mut self,
        quic_conn: &mut quiche::Connection,
        h3_conn: &mut quiche::h3::Connection,
        socket: &UdpSocket,
        local_addr: SocketAddr,
        headers_tx: AsyncStreamSender<HttpHeader, 256>,
        body_tx: AsyncStreamSender<HttpBodyChunk, 1024>,
    ) {
        let mut response_complete = false;
        let mut buf = vec![0; 65535].into_boxed_slice();

        while !response_complete {
            // Poll H3 events
            match h3_conn.poll(quic_conn) {
                Ok((_stream_id, quiche::h3::Event::Headers { list, .. })) => {
                    self.process_response_headers(list, &headers_tx);
                }
                Ok((stream_id, quiche::h3::Event::Data)) => {
                    self.process_response_data(quic_conn, h3_conn, stream_id, &body_tx);
                }
                Ok((_stream_id, quiche::h3::Event::Finished)) => {
                    // Stream finished
                    let final_byte_offset = self.bytes_received.load(Ordering::SeqCst);
                    emit!(
                        body_tx,
                        HttpBodyChunk {
                            data: Bytes::new(),
                            offset: final_byte_offset,
                            is_final: true,
                            timestamp: std::time::Instant::now(),
                        }
                    );
                    response_complete = true;
                }
                Ok(_) => {
                    // Other events
                }
                Err(quiche::h3::Error::Done) => {
                    // No more events
                    let backoff = Backoff::new();
                    backoff.snooze();
                }
                Err(e) => {
                    tracing::error!(
                        target: "quyc::protocols::h3",
                        error = %e,
                        "HTTP/3 event polling error, terminating response processing"
                    );
                    response_complete = true;
                }
            }

            // Handle QUIC I/O
            Self::handle_quic_io(quic_conn, socket, local_addr, &mut buf);
        }

        // Signal completion
        let final_byte_offset = self.bytes_received.load(Ordering::SeqCst);
        emit!(
            body_tx,
            HttpBodyChunk {
                data: Bytes::new(),
                offset: final_byte_offset,
                is_final: true,
                timestamp: std::time::Instant::now(),
            }
        );
    }
}

impl super::core::H3RequestProcessor {
    /// Process response headers
    pub(super) fn process_response_headers(
        &mut self,
        headers: Vec<quiche::h3::Header>,
        headers_tx: &AsyncStreamSender<HttpHeader, 256>,
    ) {
        let mut response_headers = HeaderMap::new();

        for header in headers {
            let name_bytes = header.name();
            let value_bytes = header.value();

            // Convert to HeaderName and HeaderValue
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name_bytes),
                HeaderValue::from_bytes(value_bytes),
            ) {
                // Store in response_headers for compression detection
                response_headers.insert(name.clone(), value.clone());

                let http_header = HttpHeader {
                    name,
                    value,
                    timestamp: std::time::Instant::now(),
                };

                // Emit header to stream
                emit!(*headers_tx, http_header);
            }
        }

        // Detect compression algorithm from response headers
        if let Some(config) = &self.config {
            self.compression_algorithm = crate::http::headers::needs_decompression(
                &response_headers,
                &config.to_http_config(),
            );

            if let Some(algo) = self.compression_algorithm {
                tracing::debug!(
                    target: "quyc::protocols::h3",
                    algorithm = %algo.encoding_name(),
                    "Response decompression will be applied in H3RequestProcessor"
                );
            }
        }
    }

    /// Process response body data
    pub(super) fn process_response_data(
        &self,
        quic_conn: &mut quiche::Connection,
        h3_conn: &mut quiche::h3::Connection,
        stream_id: u64,
        body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) {
        // Read response body
        let mut body_buf = vec![0; 4096];
        match h3_conn.recv_body(quic_conn, stream_id, &mut body_buf) {
            Ok(len) => {
                if len > 0 {
                    let raw_data = &body_buf[..len];

                    // Apply decompression if needed
                    let processed_data = if let Some(algorithm) = self.compression_algorithm {
                        match crate::http::compression::decompress_bytes_with_metrics(
                            raw_data,
                            algorithm,
                            self.stats.as_deref(),
                        ) {
                            Ok(decompressed) => {
                                tracing::debug!(
                                    target: "quyc::protocols::h3",
                                    algorithm = %algorithm.encoding_name(),
                                    compressed_size = raw_data.len(),
                                    decompressed_size = decompressed.len(),
                                    stream_id = stream_id,
                                    "Response body chunk decompressed in H3RequestProcessor"
                                );
                                Bytes::from(decompressed)
                            }
                            Err(e) => {
                                tracing::error!(
                                    target: "quyc::protocols::h3",
                                    algorithm = %algorithm.encoding_name(),
                                    error = %e,
                                    stream_id = stream_id,
                                    "Response decompression failed in H3RequestProcessor, using original data"
                                );
                                Bytes::from(raw_data.to_vec())
                            }
                        }
                    } else {
                        Bytes::from(raw_data.to_vec())
                    };

                    // Track actual byte position for proper progress reporting
                    let byte_offset = self
                        .bytes_received
                        .fetch_add(processed_data.len() as u64, Ordering::SeqCst);
                    emit!(
                        *body_tx,
                        HttpBodyChunk {
                            data: processed_data,
                            offset: byte_offset,
                            is_final: false,
                            timestamp: std::time::Instant::now(),
                        }
                    );
                }
            }
            Err(e) => {
                tracing::warn!(
                    target: "quyc::protocols::h3",
                    error = %e,
                    stream_id = stream_id,
                    "Failed to receive HTTP/3 response body"
                );
            }
        }
    }

    /// Handle QUIC I/O operations
    pub(super) fn handle_quic_io(
        quic_conn: &mut quiche::Connection,
        socket: &UdpSocket,
        local_addr: SocketAddr,
        buf: &mut [u8],
    ) {
        // Receive data
        match socket.recv_from(buf) {
            Ok((len, from)) => {
                let recv_info = quiche::RecvInfo {
                    from,
                    to: local_addr,
                };
                if let Err(e) = quic_conn.recv(&mut buf[..len], recv_info) {
                    tracing::warn!(
                        target: "quyc::protocols::h3",
                        error = %e,
                        packet_len = len,
                        "QUIC packet receive error during response processing"
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // No data available
            }
            Err(e) => {
                tracing::warn!(
                    target: "quyc::protocols::h3",
                    error = %e,
                    "UDP socket receive error during response processing"
                );
            }
        }

        // Send pending data
        loop {
            let mut out = [0; 1350];
            match quic_conn.send(&mut out) {
                Ok((len, send_info)) => {
                    if len == 0 {
                        break;
                    }
                    if let Err(e) = socket.send_to(&out[..len], send_info.to) {
                        tracing::warn!(
                            target: "quyc::protocols::h3",
                            error = %e,
                            packet_len = len,
                            destination = %send_info.to,
                            "UDP socket send error during response processing"
                        );
                    }
                }
                Err(quiche::Error::Done) => break,
                Err(e) => {
                    tracing::warn!(
                        target: "quyc::protocols::h3",
                        error = %e,
                        "QUIC send error during response processing"
                    );
                    break;
                }
            }
        }
    }
}
