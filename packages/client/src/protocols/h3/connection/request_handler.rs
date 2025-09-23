//! HTTP/3 request handling and processing
//!
//! This module provides HTTP/3 request and response handling functionality,
//! including header processing and body streaming.

use std::sync::Arc;

use ystream::prelude::*;
use quiche::h3::NameValue;

use super::types::H3Connection;

/// Create HTTP/3 headers from structured HTTP components (RFC 9114 compliant)
fn create_http3_headers(
    method: &http::Method,
    uri: &url::Url, 
    headers: &http::HeaderMap
) -> Vec<quiche::h3::Header> {
    let mut h3_headers = Vec::new();
    
    // Add pseudo-headers first (required by HTTP/3 specification)
    h3_headers.push(quiche::h3::Header::new(b":method", method.as_str().as_bytes()));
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
    h3_headers.push(quiche::h3::Header::new(b":path", path_with_query.as_bytes()));
    
    // Add regular headers (excluding HTTP/1.1-specific ones)
    for (name, value) in headers {
        let name_str = name.as_str().to_lowercase();
        // Skip HTTP/1.1-specific headers that are not allowed in HTTP/3
        if name_str != "connection" 
            && name_str != "transfer-encoding" 
            && name_str != "upgrade" 
            && name_str != "http2-settings" {
            h3_headers.push(quiche::h3::Header::new(
                name.as_str().as_bytes(),
                value.as_bytes()
            ));
        }
    }
    
    h3_headers
}

impl H3Connection {
    /// Send HTTP/3 request and return separate status, headers, and body stream
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - HTTP/3 request sending fails
    /// - Connection is closed or invalid
    /// - Protocol-level errors occur
    /// - Stream processing fails
    pub fn send_request_separated(
        &self,
        method: &http::Method,
        uri: &url::Url, 
        headers: &http::HeaderMap,
        body_data: &[u8],
        _stream_id: u64
    ) -> Result<(http::StatusCode, http::HeaderMap, AsyncStream<crate::http::HttpChunk, 1024>), String> {
        let connection = Arc::clone(&self.inner);
        let h3_conn = Arc::clone(&self.h3_conn);
        let body_data = body_data.to_vec();
        
        // Create HTTP/3 headers from structured components
        match (connection.lock(), h3_conn.lock()) {
            (Ok(mut conn), Ok(mut h3_opt)) => {
                // Initialize h3 connection if needed
                if h3_opt.is_none() {
                    let h3_config = quiche::h3::Config::new().map_err(|e| format!("H3 config failed: {e}"))?;
                    let h3 = quiche::h3::Connection::with_transport(&mut conn, &h3_config)
                        .map_err(|e| format!("H3 connection failed: {e}"))?;
                    *h3_opt = Some(h3);
                }
                
                if let Some(ref mut h3) = h3_opt.as_mut() {
                    // Create HTTP/3 headers from structured components (RFC 9114 compliant)
                    let h3_headers = create_http3_headers(method, uri, headers);
                    
                    let created_stream_id = h3.send_request(&mut *conn, &h3_headers, false)
                        .map_err(|e| format!("H3 send_request failed: {e}"))?;
                    
                    // Send body if present
                    if !body_data.is_empty() {
                        let _ = h3.send_body(&mut conn, created_stream_id, &body_data, true);
                    }
                    
                    // Poll ONCE for headers - don't consume entire stream
                    match h3.poll(&mut conn) {
                        Ok((sid, quiche::h3::Event::Headers { list, .. })) if sid == created_stream_id => {
                            // Extract status and headers
                            let mut status_code = http::StatusCode::OK;
                            let mut headers_map = http::HeaderMap::new();
                            
                            for h in &list {
                                let name_bytes = h.name();
                                let value_bytes = h.value();
                                
                                if name_bytes == b":status" {
                                    if let Ok(status_str) = std::str::from_utf8(value_bytes)
                                        && let Ok(status_u16) = status_str.parse::<u16>()
                                            && let Ok(parsed_status) = http::StatusCode::from_u16(status_u16) {
                                                status_code = parsed_status;
                                            }
                                } else if !name_bytes.starts_with(b":")
                                    && let (Ok(name), Ok(value)) = (
                                        http::HeaderName::from_bytes(name_bytes),
                                        http::HeaderValue::from_bytes(value_bytes)
                                    ) {
                                        headers_map.insert(name, value);
                                    }
                            }
                            
                            // Create body stream for remaining data
                            let conn_clone = Arc::clone(&self.inner);
                            let h3_conn_clone = Arc::clone(&self.h3_conn);
                            let body_stream = AsyncStream::with_channel(move |sender| {
                                // Continue polling for body data
                                if let (Ok(mut conn), Ok(mut h3_opt)) = (conn_clone.lock(), h3_conn_clone.lock())
                                    && let Some(ref mut h3) = h3_opt.as_mut() {
                                        loop {
                                            match h3.poll(&mut conn) {
                                                Ok((sid, quiche::h3::Event::Data)) if sid == created_stream_id => {
                                                    let mut buffer = vec![0; 4096];
                                                    match h3.recv_body(&mut conn, sid, &mut buffer) {
                                                        Ok(len) => {
                                                            buffer.truncate(len);
                                                            emit!(sender, crate::http::HttpChunk::Data(bytes::Bytes::from(buffer)));
                                                        },
                                                        Err(quiche::h3::Error::Done) => {},
                                                        Err(e) => {
                                                            emit!(sender, crate::http::HttpChunk::Error(format!("H3 recv_body failed: {e}")));
                                                            break;
                                                        }
                                                    }
                                                },
                                                Ok((sid, quiche::h3::Event::Finished)) if sid == created_stream_id => {
                                                    emit!(sender, crate::http::HttpChunk::End);
                                                    break;
                                                },
                                                Err(quiche::h3::Error::Done) => {
                                                    if conn.is_closed() { break; }
                                                },
                                                Err(e) => {
                                                    emit!(sender, crate::http::HttpChunk::Error(format!("H3 poll failed: {e}")));
                                                    break;
                                                },
                                                _ => {},
                                            }
                                        }
                                    }
                            });
                            
                            Ok((status_code, headers_map, body_stream))
                        },
                        _ => {
                            // No headers received yet - return defaults with empty body stream
                            let empty_stream = AsyncStream::with_channel(|_sender| {});
                            Ok((http::StatusCode::OK, http::HeaderMap::new(), empty_stream))
                        }
                    }
                } else {
                    Err("H3 connection not available".to_string())
                }
            },
            _ => Err("Connection mutex poisoned".to_string())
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
                        emit!(sender, crate::http::HttpChunk::Error(
                            format!("Request sending failed: {send_error}")
                        ));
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
                    emit!(sender, crate::http::HttpChunk::Error(
                        format!("Request validation failed: {validation_error}")
                    ));
                })
            }
        }
    }












}