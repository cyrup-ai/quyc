//! Quiche connection establishment functions
//!
//! This module provides functions for establishing QUIC connections
//! including client connection and server accept operations.

use std::net::{SocketAddr, UdpSocket};
use ystream::prelude::*;
use quiche::{Config, ConnectionId};

use super::chunks::QuicheConnectionChunk;
use super::connection::QuicheConnection;

/// Connect to server using synchronous Quiche APIs
#[must_use] 
pub fn connect_to_server(
    server_name: &str,
    scid: &ConnectionId,
    local: SocketAddr,
    peer: SocketAddr,
    mut config: Config,
    socket: UdpSocket,
) -> AsyncStream<QuicheConnectionChunk, 1024> {
    let server_name = server_name.to_string();
    let scid_owned = scid.to_vec();
    AsyncStream::with_channel(move |sender| {
        // Create proper ConnectionId from bytes using real quiche API
        let scid = quiche::ConnectionId::from_ref(&scid_owned);
        
        // Use real quiche::connect method with proper signature
        match quiche::connect(Some(&server_name), &scid, local, peer, &mut config) {
            Ok(connection) => {
                // Connection established successfully - emit it for use
                let quiche_conn = QuicheConnection::new(connection, socket, local, peer, false); // client
                emit!(sender, QuicheConnectionChunk::connection_ready(quiche_conn));
            }
            Err(e) => {
                emit!(
                    sender,
                    QuicheConnectionChunk::bad_chunk(format!("Connection error: {e}"))
                );
            }
        }
    })
}

/// Accept Quiche connection using synchronous APIs
#[must_use] 
pub fn accept_connection(
    scid: &ConnectionId,
    odcid: Option<&ConnectionId>,
    local: SocketAddr,
    peer: SocketAddr,
    mut config: Config,
    socket: UdpSocket,
) -> AsyncStream<QuicheConnectionChunk, 1024> {
    let scid = scid.clone();
    let odcid = odcid.cloned();
    let scid_owned = scid.to_vec();
    let odcid_owned = odcid.map(|o| o.to_vec());
    let local_addr = local;
    let peer_addr = peer;
    AsyncStream::with_channel(move |sender| {
        // Create proper ConnectionIds from bytes using real quiche API
        let scid = quiche::ConnectionId::from_vec(scid_owned);
        let odcid = odcid_owned.map(quiche::ConnectionId::from_vec);
        
        // Use real quiche::accept method with proper signature  
        match quiche::accept(
            &scid,
            odcid.as_ref(),
            local_addr,
            peer_addr,
            &mut config,
        ) {
            Ok(connection) => {
                // Connection accepted successfully - emit it for use
                let quiche_conn =
                    QuicheConnection::new(connection, socket, local_addr, peer_addr, true); // server
                emit!(sender, QuicheConnectionChunk::connection_ready(quiche_conn));
            }
            Err(e) => {
                emit!(
                    sender,
                    QuicheConnectionChunk::bad_chunk(format!("Accept error: {e}"))
                );
            }
        }
    })
}