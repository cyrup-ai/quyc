//! Stream I/O operations for Quiche connections
//!
//! This module provides stream reading and writing operations
//! using the Quiche library with elite polling patterns.

use crossbeam_utils::Backoff;
use ystream::prelude::*;
use quiche::Connection;

use crate::protocols::quiche::chunks::{QuicheStreamChunk, QuicheWriteResult};

/// Read data from specific stream using elite polling pattern
#[must_use] 
pub fn read_stream_data(
    mut connection: Connection,
    stream_id: u64,
) -> AsyncStream<QuicheStreamChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        let mut buffer = vec![0; 4096];
        let backoff = Backoff::new();

        loop {
            match connection.stream_recv(stream_id, &mut buffer) {
                Ok((bytes_read, fin)) => {
                    if bytes_read > 0 {
                        buffer.truncate(bytes_read);
                        emit!(
                            sender,
                            QuicheStreamChunk::stream_data(stream_id, buffer.clone(), fin)
                        );
                        backoff.reset();
                        buffer.resize(4096, 0); // Reset buffer for next read
                    }

                    if fin {
                        emit!(sender, QuicheStreamChunk::stream_finished(stream_id));
                        break;
                    }
                }
                Err(quiche::Error::Done) => {
                    // Elite backoff pattern - no data available, only use snooze
                    backoff.snooze();
                    continue;
                }
                Err(e) => {
                    emit!(
                        sender,
                        QuicheStreamChunk::bad_chunk(format!("Stream read error: {e}"))
                    );
                    break;
                }
            }

            // Check if connection is closed
            if connection.is_closed() {
                emit!(sender, QuicheStreamChunk::stream_finished(stream_id));
                break;
            }
        }
    })
}

/// Write data to specific stream
#[must_use] 
pub fn write_stream_data(
    mut connection: Connection,
    stream_id: u64,
    data: Vec<u8>,
    fin: bool,
) -> AsyncStream<QuicheWriteResult, 1024> {
    AsyncStream::with_channel(move |sender| {
        match connection.stream_send(stream_id, &data, fin) {
            Ok(bytes_written) => {
                emit!(
                    sender,
                    QuicheWriteResult::bytes_written(stream_id, bytes_written, fin)
                );
            }
            Err(quiche::Error::Done) => {
                // Stream is blocked
                emit!(sender, QuicheWriteResult::write_blocked(stream_id));
            }
            Err(e) => {
                emit!(
                    sender,
                    QuicheWriteResult::bad_chunk(format!("Stream write error: {e}"))
                );
            }
        }
    })
}