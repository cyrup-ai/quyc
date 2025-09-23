//! Quiche stream operations and management
//!
//! This module provides stream operations including reading readable streams,
//! opening bidirectional and unidirectional streams with proper QUIC sequencing.

use quiche::Connection;
use ystream::prelude::*;

use super::chunks::QuicheConnectionChunk;
use crate::protocols::quiche::chunks::QuicheStreamChunk;

/// Stream readable streams from Quiche connection  
#[must_use]
pub fn read_readable_streams(connection: Connection) -> AsyncStream<QuicheConnectionChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        let mut readable_streams = Vec::new();
        let mut writable_streams = Vec::new();

        // Iterate through readable streams
        for stream_id in connection.readable() {
            readable_streams.push(stream_id);
        }

        // Iterate through writable streams
        for stream_id in connection.writable() {
            writable_streams.push(stream_id);
        }

        if !readable_streams.is_empty() || !writable_streams.is_empty() {
            emit!(
                sender,
                QuicheConnectionChunk::streams_available(readable_streams, writable_streams)
            );
        } else if connection.is_closed() {
            // Use default socket addresses since they're not available in this context
            // SECURITY: Handle hardcoded address parsing gracefully to prevent panics
            let default_addr = "0.0.0.0:0"
                .parse()
                .unwrap_or_else(|_| std::net::SocketAddr::from(([0, 0, 0, 0], 0)));
            emit!(
                sender,
                QuicheConnectionChunk::connection_closed(default_addr, default_addr)
            );
        }
    })
}

/// Open bidirectional stream with proper sequence tracking
#[must_use]
pub fn open_bidirectional_stream(
    mut connection: Connection,
    is_server: bool,
) -> AsyncStream<QuicheStreamChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        // Calculate next available bidirectional stream ID based on server/client role
        // Client bidi streams: 0, 4, 8, 12... (stream_id & 0x3 == 0)
        // Server bidi streams: 1, 5, 9, 13... (stream_id & 0x3 == 1)
        let base_stream_id = u64::from(is_server);

        // Check streams to find the next available ID
        // Start from base and increment by 4 until we find an unused one
        let mut stream_id = base_stream_id;
        let max_attempts = 1024; // Reasonable limit

        for _ in 0..max_attempts {
            // Try to create the stream by sending 0-length data
            match connection.stream_send(stream_id, b"", false) {
                Ok(_) => {
                    // Stream created successfully
                    emit!(sender, QuicheStreamChunk::stream_opened(stream_id, true));
                    return;
                }
                Err(quiche::Error::StreamLimit) => {
                    // Hit stream limit, cannot create more streams
                    emit!(
                        sender,
                        QuicheStreamChunk::bad_chunk(
                            "Cannot create bidirectional stream: stream limit reached".to_string()
                        )
                    );
                    return;
                }
                Err(quiche::Error::InvalidStreamState(_)) => {
                    // Stream already exists or invalid, try next
                    stream_id += 4;
                }
                Err(e) => {
                    // Other error
                    emit!(
                        sender,
                        QuicheStreamChunk::bad_chunk(format!(
                            "Failed to create bidirectional stream {stream_id}: {e}"
                        ))
                    );
                    return;
                }
            }
        }

        // Exhausted attempts
        emit!(
            sender,
            QuicheStreamChunk::bad_chunk(format!(
                "Could not find available bidirectional stream ID after {max_attempts} attempts"
            ))
        );
    })
}

/// Open unidirectional stream with proper sequence tracking
#[must_use]
pub fn open_unidirectional_stream(
    mut connection: Connection,
    is_server: bool,
) -> AsyncStream<QuicheStreamChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        // Calculate next available unidirectional stream ID based on server/client role
        // Client uni streams: 2, 6, 10, 14... (stream_id & 0x3 == 2)
        // Server uni streams: 3, 7, 11, 15... (stream_id & 0x3 == 3)
        let base_stream_id = if is_server { 3u64 } else { 2u64 };

        // Check streams to find the next available ID
        // Start from base and increment by 4 until we find an unused one
        let mut stream_id = base_stream_id;
        let max_attempts = 1024; // Reasonable limit

        for _ in 0..max_attempts {
            // Try to create the stream by sending 0-length data
            match connection.stream_send(stream_id, b"", false) {
                Ok(_) => {
                    // Stream created successfully
                    emit!(sender, QuicheStreamChunk::stream_opened(stream_id, false));
                    return;
                }
                Err(quiche::Error::StreamLimit) => {
                    // Hit stream limit, cannot create more streams
                    emit!(
                        sender,
                        QuicheStreamChunk::bad_chunk(
                            "Cannot create unidirectional stream: stream limit reached".to_string()
                        )
                    );
                    return;
                }
                Err(quiche::Error::InvalidStreamState(_)) => {
                    // Stream already exists or invalid, try next
                    stream_id += 4;
                }
                Err(e) => {
                    // Other error
                    emit!(
                        sender,
                        QuicheStreamChunk::bad_chunk(format!(
                            "Failed to create unidirectional stream {stream_id}: {e}"
                        ))
                    );
                    return;
                }
            }
        }

        // Exhausted attempts
        emit!(
            sender,
            QuicheStreamChunk::bad_chunk(format!(
                "Could not find available unidirectional stream ID after {max_attempts} attempts"
            ))
        );
    })
}
