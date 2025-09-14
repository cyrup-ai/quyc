//! Quiche QUIC connection wrapper and management
//!
//! This module provides the main `QuicheConnection` wrapper that provides
//! streaming primitives for QUIC connections using ystream patterns.

use std::net::{SocketAddr, UdpSocket};
use bytes::Bytes;
use ystream::prelude::*;
use quiche::Connection;

use crate::protocols::quiche::chunks::{QuicheStreamChunk, QuichePacketChunk};
use super::chunks::QuicheConnectionChunk;
use super::wrappers::QuicheConnectionWrapper;
use super::streams::read_readable_streams;
use super::packets::process_incoming_packets;

/// Quiche QUIC connection wrapper providing streaming primitives
#[derive(Debug)]
pub struct QuicheConnection {
    connection: QuicheConnectionWrapper,
    socket: UdpSocket,
    local_addr: SocketAddr,
    peer_addr: SocketAddr,
    is_server: bool,
}

impl QuicheConnection {
    /// Create new connection from established Quiche connection
    #[inline]
    #[must_use] 
    pub fn new(
        connection: Connection,
        socket: UdpSocket,
        local_addr: SocketAddr,
        peer_addr: SocketAddr,
        is_server: bool,
    ) -> Self {
        Self {
            connection: QuicheConnectionWrapper::new(connection),
            socket,
            local_addr,
            peer_addr,
            is_server,
        }
    }

    /// Get connection local address
    #[inline]
    #[must_use] 
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Get connection peer address
    #[inline]
    #[must_use] 
    pub fn peer_addr(&self) -> SocketAddr {
        self.peer_addr
    }

    /// Check if connection is established
    #[inline]
    #[must_use] 
    pub fn is_established(&self) -> bool {
        self.connection.inner.is_established()
    }

    /// Check if connection is closed
    #[inline]
    #[must_use] 
    pub fn is_closed(&self) -> bool {
        self.connection.inner.is_closed()
    }

    /// Stream readable data from connection
    #[must_use] 
    pub fn readable_streams(self) -> AsyncStream<QuicheConnectionChunk, 1024> {
        read_readable_streams(self.connection.into_inner())
    }

    /// Open bidirectional stream
    #[must_use] 
    pub fn open_bidi_stream(self) -> AsyncStream<QuicheStreamChunk, 1024> {
        super::streams::open_bidirectional_stream(self.connection.into_inner(), self.is_server)
    }

    /// Open unidirectional stream
    #[must_use] 
    pub fn open_uni_stream(self) -> AsyncStream<QuicheStreamChunk, 1024> {
        super::streams::open_unidirectional_stream(self.connection.into_inner(), self.is_server)
    }

    /// Process incoming packets
    #[must_use] 
    pub fn process_packets(self, packets: Vec<Bytes>) -> AsyncStream<QuichePacketChunk, 1024> {
        process_incoming_packets(
            self.connection.into_inner(),
            packets,
            self.local_addr,
            self.peer_addr,
        )
    }
}