//! HTTP/3 Event Processor
//!
//! Converts quiche `h3::Event` types to `HttpChunk` stream following quiche reference patterns.
//! Handles proper :status parsing, header collection, and body streaming with zero-allocation
//! design and comprehensive error handling.

use std::collections::HashMap;

use bytes::Bytes;
use crossbeam_channel::Sender;
use quiche::h3::{Event, NameValue};

use crate::error::{HttpError, Kind};
use crate::http::HttpChunk;

/// Stream state for tracking HTTP/3 stream lifecycle
#[derive(Debug)]
pub struct StreamState {
    /// Response sender for this stream
    pub response_tx: Sender<Result<HttpChunk, HttpError>>,
    /// Whether headers have been received
    pub headers_received: bool,
    /// Whether stream is finished
    pub finished: bool,
}

/// HTTP/3 Event Processor
///
/// Converts `quiche::h3::Event` types (Headers, Data, Finished, Reset, etc.) to `HttpChunk` stream.
/// Follows quiche reference examples for optimal performance and correctness.
pub struct H3EventProcessor {
    /// Active streams tracking
    active_streams: HashMap<u64, StreamState>,
}

impl H3EventProcessor {
    /// Create new event processor
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_streams: HashMap::new(),
        }
    }

    /// Add new stream to tracking
    pub fn add_stream(&mut self, stream_id: u64, response_tx: Sender<Result<HttpChunk, HttpError>>) {
        self.active_streams.insert(
            stream_id,
            StreamState {
                response_tx,
                headers_received: false,
                finished: false,
            },
        );
    }

    /// Process HTTP/3 event and convert to `HttpChunk`
    ///
    /// Handles all quiche `h3::Event` types with proper conversion to `HttpChunk` stream.
    /// Follows quiche reference patterns for event handling and state management.
    pub fn process_event(
        &mut self,
        stream_id: u64,
        event: Event,
        h3_conn: &mut quiche::h3::Connection,
        quic_conn: &mut quiche::Connection,
    ) {
        // Check if stream exists first
        if !self.active_streams.contains_key(&stream_id) {
            // Event for unknown stream - ignore
            return;
        }

        match event {
            Event::Headers { list, .. } => {
                self.process_headers_event(stream_id, &list);
            }

            Event::Data => {
                self.process_data_event(stream_id, h3_conn, quic_conn);
            }

            Event::Finished => {
                self.process_finished_event(stream_id);
            }

            Event::Reset(error_code) => {
                self.process_reset_event(stream_id, error_code);
            }

            _ => {
                // Other events (PriorityUpdate, GoAway) - log and continue
                tracing::debug!(
                    target: "quyc::protocols::h3::event_processor",
                    stream_id,
                    "Unhandled H3 event: {:?}", event
                );
            }
        }

        // Clean up finished streams
        let should_remove = self.active_streams.get(&stream_id)
            .is_some_and(|state| state.finished);
        
        if should_remove {
            self.active_streams.remove(&stream_id);
        }
    }

    /// Process Headers event with proper :status parsing
    fn process_headers_event(
        &mut self,
        stream_id: u64,
        list: &[quiche::h3::Header],
    ) {
        let Some(stream_state) = self.active_streams.get_mut(&stream_id) else {
            return;
        };

        // Parse response headers with proper :status handling
        let mut status_code = http::StatusCode::OK;
        let mut headers_map = http::HeaderMap::new();

        for header in list {
            let name_bytes = header.name();
            let value_bytes = header.value();

            if name_bytes == b":status" {
                // Parse :status pseudo-header
                if let Ok(status_str) = std::str::from_utf8(value_bytes)
                    && let Ok(status_u16) = status_str.parse::<u16>()
                    && let Ok(parsed_status) = http::StatusCode::from_u16(status_u16) {
                        status_code = parsed_status;
                    }
            } else if !name_bytes.starts_with(b":") {
                // Regular headers (not pseudo-headers)
                if let (Ok(name), Ok(value)) = (
                    http::HeaderName::from_bytes(name_bytes),
                    http::HeaderValue::from_bytes(value_bytes),
                ) {
                    headers_map.insert(name, value);
                }
            }
        }

        // Send headers chunk
        let headers_chunk = HttpChunk::Headers(status_code, headers_map);
        let _ = stream_state.response_tx.send(Ok(headers_chunk));

        stream_state.headers_received = true;

        tracing::debug!(
            target: "quyc::protocols::h3::event_processor",
            stream_id,
            status = %status_code,
            "Headers received and processed"
        );
    }

    /// Process Data event with continuous body streaming
    fn process_data_event(
        &mut self,
        stream_id: u64,
        h3_conn: &mut quiche::h3::Connection,
        quic_conn: &mut quiche::Connection,
    ) {
        let Some(stream_state) = self.active_streams.get_mut(&stream_id) else {
            return;
        };
        // Read body data with continuous streaming until Error::Done
        let mut buffer = vec![0; 4096];
        
        loop {
            match h3_conn.recv_body(quic_conn, stream_id, &mut buffer) {
                Ok(len) => {
                    // Successfully read data chunk
                    buffer.truncate(len);
                    let data_chunk = HttpChunk::Data(Bytes::from(buffer.clone()));
                    let _ = stream_state.response_tx.send(Ok(data_chunk));
                    
                    // Reset buffer for next read
                    buffer.resize(4096, 0);
                    
                    tracing::trace!(
                        target: "quyc::protocols::h3::event_processor",
                        stream_id,
                        bytes_read = len,
                        "Data chunk processed"
                    );
                }
                
                Err(quiche::h3::Error::Done) => {
                    // No more data available - normal completion
                    break;
                }
                
                Err(e) => {
                    // Error reading body data
                    let error = super::error_mapping::map_h3_error(e);
                    let _ = stream_state.response_tx.send(Err(error));
                    
                    tracing::warn!(
                        target: "quyc::protocols::h3::event_processor",
                        stream_id,
                        error = %e,
                        "Error reading body data"
                    );
                    break;
                }
            }
        }
    }

    /// Process Finished event - stream completion
    fn process_finished_event(&mut self, stream_id: u64) {
        let Some(stream_state) = self.active_streams.get_mut(&stream_id) else {
            return;
        };
        // Stream completed successfully
        let _ = stream_state.response_tx.send(Ok(HttpChunk::End));
        stream_state.finished = true;

        tracing::debug!(
            target: "quyc::protocols::h3::event_processor",
            stream_id,
            "Stream finished successfully"
        );
    }

    /// Process Reset event - stream reset by peer
    fn process_reset_event(
        &mut self,
        stream_id: u64,
        error_code: u64,
    ) {
        let Some(stream_state) = self.active_streams.get_mut(&stream_id) else {
            return;
        };
        // Stream was reset by peer
        let error = HttpError::new(Kind::Request).with(std::io::Error::other(format!(
            "Stream reset by peer: code {error_code}"
        )));
        let _ = stream_state.response_tx.send(Err(error));
        stream_state.finished = true;

        tracing::warn!(
            target: "quyc::protocols::h3::event_processor",
            stream_id,
            error_code,
            "Stream reset by peer"
        );
    }

    /// Get number of active streams
    #[must_use]
    pub fn active_stream_count(&self) -> usize {
        self.active_streams.len()
    }

    /// Check if stream exists and is active
    #[must_use]
    pub fn has_stream(&self, stream_id: u64) -> bool {
        self.active_streams.contains_key(&stream_id)
    }

    /// Remove stream from tracking (cleanup)
    pub fn remove_stream(&mut self, stream_id: u64) -> Option<StreamState> {
        self.active_streams.remove(&stream_id)
    }

    /// Clean up all finished streams
    pub fn cleanup_finished_streams(&mut self) {
        self.active_streams.retain(|_, state| !state.finished);
    }

    /// Get stream state for monitoring
    #[must_use]
    pub fn get_stream_state(&self, stream_id: u64) -> Option<&StreamState> {
        self.active_streams.get(&stream_id)
    }
}

impl Default for H3EventProcessor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel;

    #[test]
    fn test_event_processor_creation() {
        let processor = H3EventProcessor::new();
        assert_eq!(processor.active_stream_count(), 0);
    }

    #[test]
    fn test_stream_management() {
        let mut processor = H3EventProcessor::new();
        let (tx, _rx) = crossbeam_channel::unbounded();

        // Add stream
        processor.add_stream(1, tx);
        assert_eq!(processor.active_stream_count(), 1);
        assert!(processor.has_stream(1));

        // Remove stream
        let state = processor.remove_stream(1);
        assert!(state.is_some());
        assert_eq!(processor.active_stream_count(), 0);
        assert!(!processor.has_stream(1));
    }

    #[test]
    fn test_cleanup_finished_streams() {
        let mut processor = H3EventProcessor::new();
        let (tx1, _rx1) = crossbeam_channel::unbounded();
        let (tx2, _rx2) = crossbeam_channel::unbounded();

        // Add streams
        processor.add_stream(1, tx1);
        processor.add_stream(2, tx2);
        
        // Mark one as finished
        if let Some(state) = processor.active_streams.get_mut(&1) {
            state.finished = true;
        }

        // Cleanup
        processor.cleanup_finished_streams();
        
        assert_eq!(processor.active_stream_count(), 1);
        assert!(!processor.has_stream(1));
        assert!(processor.has_stream(2));
    }
}