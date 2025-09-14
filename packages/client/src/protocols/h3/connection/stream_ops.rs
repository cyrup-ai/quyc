//! HTTP/3 stream operations
//!
//! This module provides HTTP/3 stream functionality, including conversion
//! to ystream `AsyncStream` and stream data handling.

use crossbeam_utils::Backoff;
use ystream::prelude::*;

use super::types::H3Stream;
use crate::prelude::HttpChunk;

impl H3Stream {
    /// Convert to `AsyncStream` for ystream integration
    #[must_use] 
    pub fn into_stream(self) -> AsyncStream<HttpChunk, 1024> {
        let stream_id = self.stream_id;
        let connection = self.connection;

        AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            let mut buffer = vec![0; 65535].into_boxed_slice();
            let backoff = Backoff::new();

            loop {
                let mut conn = match connection.lock() {
                    Ok(guard) => guard,
                    Err(_poisoned) => {
                        tracing::error!(
                            target: "quyc::protocols::h3::stream",
                            stream_id = stream_id,
                            "Connection mutex poisoned in stream {stream_id}, terminating stream"
                        );
                        emit!(sender, HttpChunk::Error(format!("Stream {stream_id} connection poisoned")));
                        return;
                    }
                };

                // Check if connection is closed
                if conn.is_closed() {
                    tracing::debug!(
                        target: "quyc::protocols::h3::stream",
                        stream_id = stream_id,
                        "Connection closed, terminating stream"
                    );
                    emit!(sender, HttpChunk::End);
                    return;
                }

                // Try to read from the stream
                match conn.stream_recv(stream_id, &mut buffer) {
                    Ok((bytes_read, finished)) => {
                        tracing::trace!(
                            target: "quyc::protocols::h3::stream",
                            stream_id = stream_id,
                            bytes_read = bytes_read,
                            finished = finished,
                            "Read data from stream"
                        );

                        // Send data if any was read
                        if bytes_read > 0 {
                            let data = bytes::Bytes::copy_from_slice(&buffer[..bytes_read]);
                            emit!(sender, HttpChunk::Data(data));
                            backoff.reset(); // Reset backoff on successful read
                        }

                        // Check if stream is finished
                        if finished {
                            tracing::debug!(
                                target: "quyc::protocols::h3::stream",
                                stream_id = stream_id,
                                "Stream finished, sending end chunk"
                            );
                            emit!(sender, HttpChunk::End);
                            return;
                        }

                        // If no data was read and stream isn't finished, continue polling
                        if bytes_read == 0 {
                            backoff.snooze();
                            continue;
                        }
                    }
                    Err(quiche::Error::Done) => {
                        // No data available, continue polling with backoff
                        backoff.snooze();
                        continue;
                    }
                    Err(quiche::Error::InvalidStreamState(_state)) => {
                        tracing::warn!(
                            target: "quyc::protocols::h3::stream",
                            stream_id = stream_id,
                            "Stream in invalid state - assuming closed"
                        );

                        // Stream is in invalid state, treat as closed
                        emit!(sender, HttpChunk::End);
                        return;
                    }
                    Err(e) => {
                        tracing::error!(
                            target: "quyc::protocols::h3::stream",
                            stream_id = stream_id,
                            error = %e,
                            "Stream recv error"
                        );
                        emit!(sender, HttpChunk::Error(format!(
                            "Stream {stream_id} recv failed: {e}"
                        )));
                        return;
                    }
                }

                // Yield to prevent tight loop
                if backoff.is_completed() {
                    tracing::trace!(
                        target: "quyc::protocols::h3::stream", 
                        stream_id = stream_id,
                        "Backoff completed, continuing stream processing"
                    );
                    backoff.reset();
                }
            }
        })
    }

    /// Send data to this HTTP/3 stream
    ///
    /// # Errors
    /// Returns `quiche::Error` if the QUIC connection fails, stream is closed,
    /// or if there are issues with the underlying HTTP/3 protocol handling.
    pub fn send_data(&self, data: &[u8], finished: bool) -> Result<usize, quiche::Error> {
        let mut conn = self.connection.lock().map_err(|_| {
            tracing::error!(
                target: "quyc::protocols::h3::stream",
                stream_id = self.stream_id,
                "Connection mutex poisoned during send"
            );
            quiche::Error::Done  // Use a valid error variant
        })?;

        match conn.stream_send(self.stream_id, data, finished) {
            Ok(bytes_sent) => {
                tracing::trace!(
                    target: "quyc::protocols::h3::stream",
                    stream_id = self.stream_id,
                    bytes_sent = bytes_sent,
                    finished = finished,
                    "Sent data to stream"
                );
                Ok(bytes_sent)
            }
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h3::stream",
                    stream_id = self.stream_id,
                    error = %e,
                    "Failed to send data to stream"
                );
                Err(e)
            }
        }
    }

    /// Check if the stream is finished
    pub fn is_finished(&self) -> bool {
        if let Ok(conn) = self.connection.lock() {
            conn.stream_finished(self.stream_id)
        } else {
            tracing::error!(
                target: "quyc::protocols::h3::stream",
                stream_id = self.stream_id,
                "Connection mutex poisoned when checking stream finished state"
            );
            true // Assume finished if mutex is poisoned
        }
    }

    /// Get the stream ID
    #[must_use]
    pub fn stream_id(&self) -> u64 {
        self.stream_id
    }
}