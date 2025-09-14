//! Connection and stream wrappers for Quiche types
//!
//! This module provides wrapper types for Quiche connections and streams
//! to provide proper Debug implementations and streaming interfaces.

use bytes::Bytes;
use ystream::prelude::*;
use quiche::Connection;

use crate::protocols::quiche::chunks::{QuicheStreamChunk, QuicheWriteResult};
use super::io::{read_stream_data, write_stream_data};

/// Debug wrapper for `quiche::Connection`
pub struct QuicheConnectionWrapper {
    pub inner: Connection,
}

impl std::fmt::Debug for QuicheConnectionWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuicheConnectionWrapper")
            .field("inner", &"<quiche::Connection>")
            .finish()
    }
}

impl QuicheConnectionWrapper {
    #[inline]
    #[must_use] 
    pub fn new(connection: Connection) -> Self {
        Self { inner: connection }
    }

    #[inline]
    pub fn inner(&mut self) -> &mut Connection {
        &mut self.inner
    }

    #[inline]
    #[must_use] 
    pub fn into_inner(self) -> Connection {
        self.inner
    }
}

/// Quiche stream wrapper for individual stream operations
#[derive(Debug)]
pub struct QuicheStreamWrapper {
    connection: Option<QuicheConnectionWrapper>,
    stream_id: u64,
    error: Option<String>,
}

impl QuicheStreamWrapper {
    #[inline]
    #[must_use] 
    pub fn new(connection: Connection, stream_id: u64) -> Self {
        Self {
            connection: Some(QuicheConnectionWrapper::new(connection)),
            stream_id,
            error: None,
        }
    }

    #[inline]
    #[must_use] 
    pub fn stream_id(&self) -> u64 {
        self.stream_id
    }

    /// Read data from this stream
    #[must_use] 
    pub fn read_data(self) -> AsyncStream<QuicheStreamChunk, 1024> {
        if let Some(connection) = self.connection {
            read_stream_data(connection.into_inner(), self.stream_id)
        } else {
            AsyncStream::with_channel(move |sender| {
                emit!(
                    sender,
                    QuicheStreamChunk::bad_chunk("No connection available for read".to_string())
                );
            })
        }
    }

    /// Write data to this stream
    #[must_use] 
    pub fn write_data(self, data: Vec<u8>, fin: bool) -> AsyncStream<QuicheWriteResult, 1024> {
        if let Some(connection) = self.connection {
            write_stream_data(connection.into_inner(), self.stream_id, data, fin)
        } else {
            AsyncStream::with_channel(move |sender| {
                emit!(
                    sender,
                    QuicheWriteResult::bad_chunk("No connection available for write".to_string())
                );
            })
        }
    }

    /// Write bytes to this stream
    pub fn write_bytes(self, data: &Bytes, fin: bool) -> AsyncStream<QuicheWriteResult, 1024> {
        if let Some(connection) = self.connection {
            write_stream_data(connection.into_inner(), self.stream_id, data.to_vec(), fin)
        } else {
            AsyncStream::with_channel(move |sender| {
                emit!(
                    sender,
                    QuicheWriteResult::bad_chunk(
                        "No connection available for write_bytes".to_string()
                    )
                );
            })
        }
    }
}

impl MessageChunk for QuicheStreamWrapper {
    fn bad_chunk(error_message: String) -> Self {
        Self {
            connection: None,
            stream_id: 0,
            error: Some(error_message),
        }
    }

    fn is_error(&self) -> bool {
        self.error.is_some()
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Default for QuicheStreamWrapper {
    fn default() -> Self {
        Self::bad_chunk("Default QuicheStreamWrapper".to_string())
    }
}