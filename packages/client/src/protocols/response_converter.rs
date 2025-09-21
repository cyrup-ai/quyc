//! `HttpResponse` conversion utilities
//!
//! Converts `AsyncStream`<`HttpChunk`, 1024> from protocol implementations to canonical `HttpResponse`
//! with proper header parsing, status extraction, and body stream conversion.

use std::time::Instant;

use ystream::{AsyncStream, emit};
use http::StatusCode;
use bytes::Bytes;

use crate::prelude::*;
use crate::http::response::{HttpResponse, HttpBodyChunk};

/// Convert structured `HttpChunk` stream to `HttpResponse`
///
/// Processes structured `HttpChunk` data from H2/H3 adapters to build `HttpResponse`.
/// Both H2 and H3 adapters emit structured data that's already parsed:
/// - `HttpChunk::Headers` contains parsed status and headers
/// - `HttpChunk::Data` contains body data chunks
/// - `HttpChunk::Trailers` contains trailer headers
/// - `HttpChunk::End` signals stream completion
///
/// # Arguments
/// * `chunk_stream` - Structured `HttpChunk` stream from H2/H3 adapters
/// * `stream_id` - The stream ID for the response
///
/// # Returns
/// * `HttpResponse` - Complete response with headers and streaming body
///
/// # Architecture
/// - Direct structured data handling (no HTTP/1.1 parsing needed)
/// - Real-time streaming for large files (70GB+)
/// - Maintains zero-allocation patterns where possible
/// - Production-safe error handling
#[must_use] 
#[allow(clippy::too_many_lines)]
pub fn convert_http_chunks_to_response(
    chunk_stream: AsyncStream<HttpChunk, 1024>,
    stream_id: u64,
    version: http::Version,
) -> HttpResponse {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};
    
    tracing::info!("Response converter called with stream_id: {}", stream_id);
    
    // Create shared atomic status that can be set from the processing task
    let shared_status = Arc::new(AtomicU16::new(200)); // Default to 200 OK
    let status_for_task = shared_status.clone();
    
    // Track cumulative byte offset for RFC-compliant chunk assembly
    let current_offset = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let offset_for_task = current_offset.clone();
    
    // Create header and trailer streams for the response
    let (headers_sender, headers_stream) = AsyncStream::<crate::http::response::HttpHeader, 256>::channel();
    let (trailers_sender, trailers_stream) = AsyncStream::<crate::http::response::HttpHeader, 64>::channel();
    
    // Clone senders for use in processing task
    let headers_sender_clone = headers_sender.clone();
    let trailers_sender_clone = trailers_sender.clone();
    
    // Transform HttpChunk stream directly to HttpBodyChunk stream using with_channel
    // Process chunks as they arrive in real-time (RFC-compliant for HTTP/2 frame ordering)
    let body_stream = AsyncStream::<HttpBodyChunk, 1024>::with_channel(move |sender| {
        // Process chunks synchronously in the producer thread (ystream pattern)
        for chunk in chunk_stream {
                tracing::debug!("Response converter processing chunk: {:?}",
                              match &chunk {
                                  HttpChunk::Headers(status, _) => format!("Headers({status})"),
                                  HttpChunk::Data(data) => format!("Data({} bytes)", data.len()),
                                  HttpChunk::End => "End".to_string(),
                                  HttpChunk::Error(e) => format!("Error({e})"),
                                  _ => format!("{chunk:?}"),
                              });

                let body_chunk = match chunk {
                HttpChunk::Headers(status, headers) => {
                    tracing::info!("Response converter received headers: status={}, headers_count={}", status, headers.len());

                    // Store status code in shared atomic for later retrieval
                    status_for_task.store(status.as_u16(), Ordering::Release);

                    // Emit headers directly from structured data
                    for (name, value) in &headers {
                        let header = crate::http::response::HttpHeader {
                            name: name.clone(),
                            value: value.clone(),
                            timestamp: Instant::now(),
                        };
                        // Emit header using proper ystream pattern
                        emit!(headers_sender_clone, header);
                    }

                    // Return empty body chunk for headers
                    HttpBodyChunk {
                        data: Bytes::new(),
                        offset: 0,
                        is_final: false,
                        timestamp: Instant::now(),
                    }
                }
                HttpChunk::Data(data) => {
                    let data_len = data.len();
                    tracing::debug!("Response converter received data chunk: {} bytes", data_len);
                    
                    // Get current offset and update atomically for RFC compliance
                    let chunk_offset = offset_for_task.fetch_add(data_len as u64, std::sync::atomic::Ordering::AcqRel);

                    // Return body data directly from structured chunk
                    HttpBodyChunk {
                        data,
                        offset: chunk_offset,
                        is_final: false,
                        timestamp: Instant::now(),
                    }
                }
                HttpChunk::Trailers(trailers) => {
                    // Emit trailers from structured data
                    for (name, value) in &trailers {
                        let trailer = crate::http::response::HttpHeader {
                            name: name.clone(),
                            value: value.clone(),
                            timestamp: Instant::now(),
                        };
                        emit!(trailers_sender_clone, trailer);
                    }

                    // Return final chunk after trailers
                    HttpBodyChunk {
                        data: Bytes::new(),
                        offset: 0,
                        is_final: true,
                        timestamp: Instant::now(),
                    }
                }
                HttpChunk::End => {
                    // Return final chunk for end of stream
                    HttpBodyChunk {
                        data: Bytes::new(),
                        offset: 0,
                        is_final: true,
                        timestamp: Instant::now(),
                    }
                }
                HttpChunk::Error(error_msg) => {
                    // Return error as final chunk
                    HttpBodyChunk {
                        data: Bytes::from(error_msg.into_bytes()),
                        offset: 0,
                        is_final: true,
                        timestamp: Instant::now(),
                    }
                }
                // Handle legacy chunk types for backward compatibility
                HttpChunk::Body(data) | HttpChunk::Chunk(data) => {
                    let data_len = data.len();
                    let chunk_offset = offset_for_task.fetch_add(data_len as u64, std::sync::atomic::Ordering::AcqRel);
                    
                    HttpBodyChunk {
                        data,
                        offset: chunk_offset,
                        is_final: false,
                        timestamp: Instant::now(),
                    }
                }
            };
            
            // Emit the transformed chunk using ystream pattern
            emit!(sender, body_chunk);
        }
    });
    
    // Create HttpResponse and set the status from shared atomic
    let response = HttpResponse::new(
        headers_stream,
        body_stream,
        trailers_stream,
        version, // Use actual protocol version for RFC compliance
        stream_id,
    );
    
    // Set default status from the shared atomic (will be updated by the processing task)
    let status_code = shared_status.load(Ordering::Acquire);
    if let Ok(status) = StatusCode::from_u16(status_code) {
        response.set_status(status);
    }
    
    response
}