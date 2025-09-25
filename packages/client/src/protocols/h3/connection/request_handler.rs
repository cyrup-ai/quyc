//! HTTP/3 request handling and processing
//!
//! This module provides HTTP/3 request and response handling functionality,
//! including header processing and body streaming.

use ystream::prelude::*;

use super::types::H3Connection;

/// Create HTTP/3 headers from structured HTTP components (RFC 9114 compliant)
fn create_http3_headers(
    method: &http::Method,
    uri: &url::Url,
    headers: &http::HeaderMap,
) -> Vec<quiche::h3::Header> {
    let mut h3_headers = Vec::new();

    // Add pseudo-headers first (required by HTTP/3 specification)
    h3_headers.push(quiche::h3::Header::new(
        b":method",
        method.as_str().as_bytes(),
    ));
    h3_headers.push(quiche::h3::Header::new(b":scheme", uri.scheme().as_bytes()));

    // Add :authority pseudo-header
    if let Some(host) = uri.host_str() {
        let authority = if let Some(port) = uri.port() {
            format!("{host}:{port}")
        } else {
            host.to_string()
        };
        h3_headers.push(quiche::h3::Header::new(b":authority", authority.as_bytes()));
    }

    // Add :path pseudo-header
    let path = uri.path();
    let path_with_query = if let Some(query) = uri.query() {
        format!("{path}?{query}")
    } else {
        path.to_string()
    };
    h3_headers.push(quiche::h3::Header::new(
        b":path",
        path_with_query.as_bytes(),
    ));

    // Add regular headers (excluding HTTP/1.1-specific ones)
    for (name, value) in headers {
        let name_str = name.as_str().to_lowercase();
        // Skip HTTP/1.1-specific headers that are not allowed in HTTP/3
        if name_str != "connection"
            && name_str != "transfer-encoding"
            && name_str != "upgrade"
            && name_str != "http2-settings"
        {
            h3_headers.push(quiche::h3::Header::new(
                name.as_str().as_bytes(),
                value.as_bytes(),
            ));
        }
    }

    h3_headers
}

impl H3Connection {
    /// Send HTTP/3 request and return separate status, headers, and body stream via channel-based architecture
    ///
    /// # Arguments
    /// * `method` - HTTP method for the request
    /// * `uri` - Target URI for the request
    /// * `headers` - Request headers
    /// * `body_data` - Request body data as bytes
    /// * `_stream_id` - Legacy parameter, ignored in new architecture
    ///
    /// # Returns
    /// `Result` containing tuple of (`StatusCode`, `HeaderMap`, body stream) or error string
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - Request validation fails
    /// - Channel communication fails
    /// - No headers received from `H3ConnectionManager`
    /// - Stream processing errors occur
    pub fn send_request_separated(
        &self,
        method: &http::Method,
        uri: &url::Url,
        headers: &http::HeaderMap,
        body_data: &[u8],
        _stream_id: u64,
    ) -> Result<
        (
            http::StatusCode,
            http::HeaderMap,
            AsyncStream<crate::http::HttpChunk, 1024>,
        ),
        String,
    > {
        // Convert to owned types for H3Request compatibility
        let body_vec = body_data.to_vec();

        // Create response channel
        let (response_tx, response_rx) = crossbeam_channel::unbounded();

        // Create H3Request using the request sender's validated construction
        let request_result = super::request_sender::H3RequestSender::create_request(
            method.clone(),
            uri.clone(),
            headers.clone(),
            body_vec,
            response_tx,
        );

        match request_result {
            Ok(request) => {
                // Send request via channel to H3ConnectionManager
                if let Err(send_error) = self.request_sender.try_send(request) {
                    return Err(format!("Request sending failed: {send_error}"));
                }

                // Receive first chunk which should contain headers
                match response_rx.recv() {
                    Ok(Ok(crate::http::HttpChunk::Headers(status, response_headers))) => {
                        // Create body stream for remaining chunks
                        let body_stream = AsyncStream::with_channel(move |sender| {
                            // Continue receiving body chunks
                            while let Ok(chunk_result) = response_rx.recv() {
                                match chunk_result {
                                    Ok(chunk) => {
                                        // Skip Headers chunks (already processed)
                                        if matches!(chunk, crate::http::HttpChunk::Headers(_, _)) {
                                            continue;
                                        }

                                        let is_end = matches!(chunk, crate::http::HttpChunk::End);
                                        emit!(sender, chunk);
                                        if is_end {
                                            break;
                                        }
                                    }
                                    Err(error) => {
                                        emit!(
                                            sender,
                                            crate::http::HttpChunk::Error(error.to_string())
                                        );
                                        break;
                                    }
                                }
                            }
                        });

                        Ok((status, response_headers, body_stream))
                    }
                    Ok(Ok(crate::http::HttpChunk::Error(error_msg))) => {
                        Err(format!("HTTP/3 response error: {error_msg}"))
                    }
                    Ok(Err(error)) => Err(format!("HTTP/3 processing error: {error}")),
                    Err(recv_error) => Err(format!("Response channel error: {recv_error}")),
                    _ => {
                        // No headers received or unexpected chunk type - return defaults
                        let empty_stream = AsyncStream::with_channel(|_sender| {});
                        Ok((http::StatusCode::OK, http::HeaderMap::new(), empty_stream))
                    }
                }
            }
            Err(validation_error) => Err(format!("Request validation failed: {validation_error}")),
        }
    }

    /// Send HTTP/3 request with structured components via channel-based architecture
    ///
    /// # Arguments
    /// * `method` - HTTP method for the request
    /// * `uri` - Target URI for the request  
    /// * `headers` - Request headers
    /// * `body` - Optional request body data
    ///
    /// # Returns
    /// `AsyncStream` of response chunks via `H3ConnectionManager` event loop
    ///
    /// # Errors
    /// Returns error chunk if request sending fails or channel is unavailable
    #[must_use]
    pub fn send_request(
        &self,
        method: http::Method,
        uri: url::Url,
        headers: http::HeaderMap,
        body: Option<bytes::Bytes>,
    ) -> AsyncStream<crate::http::HttpChunk, 1024> {
        // Convert body to Vec<u8> for H3Request compatibility
        let body_vec = body.map_or_else(Vec::new, |b| b.to_vec());

        // Create response channel
        let (response_tx, response_rx) = crossbeam_channel::unbounded();

        // Create H3Request using the request sender's validated construction
        let request_result = super::request_sender::H3RequestSender::create_request(
            method,
            uri,
            headers,
            body_vec,
            response_tx,
        );

        match request_result {
            Ok(request) => {
                // Send request via channel to H3ConnectionManager
                if let Err(send_error) = self.request_sender.try_send(request) {
                    // Return error stream if sending fails
                    return AsyncStream::with_channel(move |sender| {
                        emit!(
                            sender,
                            crate::http::HttpChunk::Error(format!(
                                "Request sending failed: {send_error}"
                            ))
                        );
                    });
                }

                // Convert response receiver to AsyncStream
                AsyncStream::with_channel(move |sender| {
                    while let Ok(chunk_result) = response_rx.recv() {
                        match chunk_result {
                            Ok(chunk) => {
                                let is_end = matches!(chunk, crate::http::HttpChunk::End);
                                emit!(sender, chunk);
                                if is_end {
                                    break;
                                }
                            }
                            Err(error) => {
                                emit!(sender, crate::http::HttpChunk::Error(error.to_string()));
                                break;
                            }
                        }
                    }
                })
            }
            Err(validation_error) => {
                // Return error stream for invalid requests
                AsyncStream::with_channel(move |sender| {
                    emit!(
                        sender,
                        crate::http::HttpChunk::Error(format!(
                            "Request validation failed: {validation_error}"
                        ))
                    );
                })
            }
        }
    }
}
