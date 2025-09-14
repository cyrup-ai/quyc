//! Quiche connection state and event chunks
//!
//! This module provides chunk types for QUIC connection lifecycle events,
//! stream state changes, and packet processing results.

use std::net::SocketAddr;
use ystream::prelude::*;

use super::connection::QuicheConnection;

/// Quiche connection state chunk for connection lifecycle events
#[derive(Debug)]
pub struct QuicheConnectionChunk {
    pub local_addr: Option<SocketAddr>,
    pub peer_addr: Option<SocketAddr>,
    pub is_established: bool,
    pub is_closed: bool,
    pub timeout_ms: Option<u64>,
    pub error: Option<String>,
    pub connection: Option<QuicheConnection>,
}

impl QuicheConnectionChunk {
    #[inline]
    #[must_use] 
    pub fn established(local: SocketAddr, peer: SocketAddr) -> Self {
        Self {
            local_addr: Some(local),
            peer_addr: Some(peer),
            is_established: true,
            is_closed: false,
            timeout_ms: None,
            error: None,
            connection: None,
        }
    }

    #[inline]
    #[must_use] 
    pub fn connection_ready(connection: QuicheConnection) -> Self {
        let local = connection.local_addr();
        let peer = connection.peer_addr();
        Self {
            local_addr: Some(local),
            peer_addr: Some(peer),
            is_established: true,
            is_closed: false,
            timeout_ms: None,
            error: None,
            connection: Some(connection),
        }
    }

    #[inline]
    #[must_use] 
    pub fn connection_closed(local: SocketAddr, peer: SocketAddr) -> Self {
        Self {
            local_addr: Some(local),
            peer_addr: Some(peer),
            is_established: false,
            is_closed: true,
            timeout_ms: None,
            error: None,
            connection: None,
        }
    }

    #[inline]
    #[must_use] 
    pub fn timeout_event(timeout_ms: u64) -> Self {
        Self {
            local_addr: None,
            peer_addr: None,
            is_established: false,
            is_closed: false,
            timeout_ms: Some(timeout_ms),
            error: None,
            connection: None,
        }
    }

    #[inline]
    #[must_use] 
    pub fn streams_available(_readable_streams: Vec<u64>, _writable_streams: Vec<u64>) -> Self {
        Self {
            local_addr: None,
            peer_addr: None,
            is_established: true,
            is_closed: false,
            timeout_ms: None,
            error: None,
            connection: None,
        }
    }
}

impl MessageChunk for QuicheConnectionChunk {
    fn bad_chunk(error: String) -> Self {
        Self {
            local_addr: None,
            peer_addr: None,
            is_established: false,
            is_closed: false,
            timeout_ms: None,
            error: Some(error),
            connection: None,
        }
    }

    fn is_error(&self) -> bool {
        self.error.is_some()
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Default for QuicheConnectionChunk {
    fn default() -> Self {
        Self::bad_chunk("Default QuicheConnectionChunk".to_string())
    }
}

impl Clone for QuicheConnectionChunk {
    fn clone(&self) -> Self {
        Self {
            local_addr: self.local_addr,
            peer_addr: self.peer_addr,
            is_established: self.is_established,
            is_closed: self.is_closed,
            timeout_ms: self.timeout_ms,
            error: self.error.clone(),
            connection: None, // Don't clone connections - they represent unique network state
        }
    }
}