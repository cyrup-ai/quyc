//! Packet processing for Quiche connections
//!
//! This module provides packet processing functionality for incoming
//! QUIC packets using the Quiche library.

use bytes::Bytes;
use quiche::Connection;
use std::net::SocketAddr;
use ystream::prelude::*;

use crate::protocols::quiche::chunks::QuichePacketChunk;

/// Process incoming packets
#[must_use]
pub fn process_incoming_packets(
    mut connection: Connection,
    packets: Vec<Bytes>,
    local_addr: SocketAddr,
    peer_addr: SocketAddr,
) -> AsyncStream<QuichePacketChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        for packet in packets {
            // Convert Bytes to mutable buffer for quiche recv
            let mut packet_buf = packet.to_vec();
            match connection.recv(
                &mut packet_buf,
                quiche::RecvInfo {
                    to: local_addr,  // Correct: Use actual local socket address
                    from: peer_addr, // Correct: Use actual peer socket address
                },
            ) {
                Ok(bytes_processed) => {
                    emit!(
                        sender,
                        QuichePacketChunk::packet_processed(
                            bytes_processed,
                            peer_addr,  // from
                            local_addr  // to
                        )
                    );
                }
                Err(e) => {
                    emit!(
                        sender,
                        QuichePacketChunk::bad_chunk(format!("Packet processing error: {e}"))
                    );
                }
            }
        }
    })
}
