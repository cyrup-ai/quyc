//!
//! This module provides core HTTP/3 connection operations including
//! sending data, receiving data, and connection lifecycle management.

use ystream::prelude::*;

use super::types::H3Connection;
use crate::protocols::frames::FrameChunk;

impl H3Connection {
    /// Send data through HTTP/3 connection using direct connection access
    #[must_use] 
    pub fn send_data(
        &self,
        data: Vec<u8>,
    ) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        let connection = self.inner.clone();
        
        AsyncStream::with_channel(move |sender| {
            match connection.lock() {
                Ok(mut conn) => {
                    // Use the QUIC connection to send data
                    match conn.stream_send(0, &data, true) {
                        Ok(_bytes_sent) => {
                            let frame = crate::protocols::frames::H3Frame::Data {
                                stream_id: 0,
                                data,
                            };
                            emit!(sender, FrameChunk::h3_frame(frame));
                        },
                        Err(e) => {
                            emit!(sender, FrameChunk::bad_chunk(
                                format!("Stream send failed: {e}")
                            ));
                        }
                    }
                },
                Err(_) => {
                    emit!(sender, FrameChunk::bad_chunk(
                        "Connection mutex poisoned".to_string()
                    ));
                }
            }
        })
    }

    /// Receive data from HTTP/3 connection using direct connection access
    #[must_use] 
    pub fn receive_data(&self) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        let connection = self.inner.clone();
        
        AsyncStream::with_channel(move |sender| {
            match connection.lock() {
                Ok(mut conn) => {
                    let mut buffer = vec![0u8; 65535];
                    
                    match conn.stream_recv(0, &mut buffer) {
                        Ok((bytes_read, _finished)) => {
                            if bytes_read > 0 {
                                let data = buffer[..bytes_read].to_vec();
                                let frame = crate::protocols::frames::H3Frame::Data {
                                    stream_id: 0,
                                    data,
                                };
                                emit!(sender, FrameChunk::h3_frame(frame));
                            }
                        },
                        Err(e) => {
                            emit!(sender, FrameChunk::bad_chunk(
                                format!("Stream recv failed: {e}")
                            ));
                        }
                    }
                },
                Err(_) => {
                    emit!(sender, FrameChunk::bad_chunk(
                        "Connection mutex poisoned".to_string()
                    ));
                }
            }
        })
    }

    /// Close HTTP/3 connection gracefully using the inner connection
    #[must_use] 
    pub fn close(&self) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        let connection = self.inner.clone();
        
        AsyncStream::with_channel(move |sender| {
            match connection.lock() {
                Ok(mut conn) => {
                    match conn.close(true, 0x100, b"HTTP/3 connection closed by application") {
                        Ok(()) => {
                            let frame = crate::protocols::frames::H3Frame::ConnectionClose {
                                error_code: 0x100,
                                reason: "Connection closed gracefully".to_string(),
                            };
                            emit!(sender, crate::protocols::frames::FrameChunk::h3_frame(frame));
                        },
                        Err(e) => {
                            emit!(sender, crate::protocols::frames::FrameChunk::bad_chunk(
                                format!("QUIC close failed: {e}")
                            ));
                        }
                    }
                },
                Err(_) => {
                    emit!(sender, crate::protocols::frames::FrameChunk::bad_chunk(
                        "Connection mutex poisoned during close".to_string()
                    ));
                }
            }
        })
    }

    /// Check if the connection is closed using the inner connection
    pub fn is_closed(&self) -> bool {
        match self.inner.lock() {
            Ok(guard) => guard.is_closed(),
            Err(_poisoned) => {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    "Connection mutex poisoned when checking closed state, assuming closed"
                );
                // If mutex is poisoned, assume connection is closed for safety
                true
            }
        }
    }
}