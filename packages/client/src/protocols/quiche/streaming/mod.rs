//! Quiche QUIC Streaming Implementation
//!
//! This module provides streaming primitives for Quiche QUIC connections using ystream patterns.
//! All operations follow zero-allocation streaming architecture with error-as-data patterns.
//!
//! This module has been decomposed into logical components:
//! - `chunks`: Connection state and event chunk types
//! - `connection`: Main `QuicheConnection` wrapper with streaming primitives
//! - `establishment`: Connection establishment (connect/accept) functions
//! - `streams`: Stream operations and management
//! - `packets`: Packet processing functionality
//! - `io`: Stream I/O operations with elite polling
//! - `wrappers`: Debug wrapper types for Quiche connections and streams

pub mod chunks;
pub mod connection;
pub mod establishment;
pub mod io;
pub mod packets;
pub mod streams;
pub mod wrappers;

// Re-export all public types for backward compatibility
pub use chunks::QuicheConnectionChunk;
pub use connection::QuicheConnection;
pub use establishment::{accept_connection, connect_to_server};
pub use io::{read_stream_data, write_stream_data};
pub use packets::process_incoming_packets;
pub use streams::{open_bidirectional_stream, open_unidirectional_stream, read_readable_streams};
pub use wrappers::{QuicheConnectionWrapper, QuicheStreamWrapper};
