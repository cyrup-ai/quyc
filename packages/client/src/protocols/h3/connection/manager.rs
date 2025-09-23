//! HTTP/3 Connection Manager
//!
//! Single-threaded event loop managing UDP socket, QUIC connection, and HTTP/3 events.
//! Follows quiche reference patterns for optimal performance and correctness.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Instant;

use bytes::Bytes;
use crossbeam_channel::{Receiver, Sender, TryRecvError};
use mio::{Events, Interest, Poll, Token};
use quiche::h3::NameValue;

use super::request_sender::H3Request;
use crate::error::{HttpError, Kind};
use crate::http::HttpChunk;
use crate::protocols::strategy::{CongestionControl, H3Config};

/// Maximum UDP datagram size for optimal performance
const MAX_DATAGRAM_SIZE: usize = 1350;

/// UDP buffer size for receiving packets
const UDP_BUFFER_SIZE: usize = 65535;

/// Token for UDP socket in mio event loop
const UDP_TOKEN: Token = Token(0);

/// Response sender type alias for clarity
pub type ResponseSender = Sender<Result<HttpChunk, HttpError>>;

/// Stream state tracking for concurrent streams
#[derive(Debug)]
struct StreamState {
    /// Response sender for this stream
    response_tx: ResponseSender,
    /// Stream creation timestamp for timeout tracking
    created_at: Instant,
    /// Whether headers have been received
    headers_received: bool,
    /// Whether stream is finished
    finished: bool,
}

/// HTTP/3 Connection Manager
///
/// Manages a single HTTP/3 connection with event-driven UDP I/O,
/// QUIC protocol handling, and HTTP/3 stream multiplexing.
pub struct H3ConnectionManager {
    /// UDP socket for QUIC transport
    socket: mio::net::UdpSocket,
    /// Event loop for UDP I/O
    poll: Poll,
    /// QUIC connection state
    quic_conn: quiche::Connection,
    /// HTTP/3 connection (available after handshake)
    h3_conn: Option<quiche::h3::Connection>,

    /// Channel for receiving requests
    request_rx: Receiver<H3Request>,

    /// Local UDP socket address
    local_addr: SocketAddr,
    /// Remote server address
    peer_addr: SocketAddr,

    /// Whether QUIC handshake is complete
    is_established: bool,
    /// Connection start time for timeout calculations
    connection_start: Instant,

    /// Pre-allocated UDP read buffer
    read_buf: Box<[u8]>,
    /// Pre-allocated UDP write buffer
    write_buf: Box<[u8; MAX_DATAGRAM_SIZE]>,

    /// Active streams tracking
    active_streams: HashMap<u64, StreamState>,
    /// Next client stream ID (odd numbers for client-initiated)
    next_stream_id: u64,

    /// Configuration
    config: H3Config,
}

impl H3ConnectionManager {
    /// Create new HTTP/3 connection manager
    ///
    /// # Arguments
    /// * `peer_addr` - Remote server address
    /// * `request_rx` - Channel for receiving requests
    /// * `config` - HTTP/3 configuration
    ///
    /// # Returns
    /// New connection manager or error
    ///
    /// # Errors
    ///
    /// Returns an error if UDP socket binding fails or QUIC configuration is invalid.
    pub fn new(
        peer_addr: SocketAddr,
        request_rx: Receiver<H3Request>,
        config: H3Config,
    ) -> Result<Self, HttpError> {
        // Create UDP socket with appropriate binding
        let bind_addr = Self::resolve_local_address(&config, &peer_addr);
        let mut socket = mio::net::UdpSocket::bind(bind_addr).map_err(|e| {
            HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                "UDP socket bind failed: {e}"
            )))
        })?;

        let local_addr = socket.local_addr().map_err(|e| {
            HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                "Failed to get local address: {e}"
            )))
        })?;

        // Create mio event loop
        let poll = Poll::new().map_err(|e| {
            HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                "Failed to create event loop: {e}"
            )))
        })?;

        // Register UDP socket for read events
        poll.registry()
            .register(&mut socket, UDP_TOKEN, Interest::READABLE)
            .map_err(|e| {
                HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                    "Failed to register socket: {e}"
                )))
            })?;

        // Create QUIC configuration
        let mut quic_config = Self::create_quiche_config(&config)?;

        // Generate connection ID
        let scid = Self::generate_connection_id();

        // Create QUIC connection
        let quic_conn = quiche::connect(None, &scid, local_addr, peer_addr, &mut quic_config)
            .map_err(|e| {
                HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                    "QUIC connection failed: {e}"
                )))
            })?;

        Ok(Self {
            socket,
            poll,
            quic_conn,
            h3_conn: None,
            request_rx,
            local_addr,
            peer_addr,
            is_established: false,
            connection_start: Instant::now(),
            read_buf: vec![0; UDP_BUFFER_SIZE].into_boxed_slice(),
            write_buf: Box::new([0; MAX_DATAGRAM_SIZE]),
            active_streams: HashMap::new(),
            next_stream_id: 1, // Client streams start at 1 and increment by 2
            config,
        })
    }

    /// Main event loop - runs until connection closes or error
    ///
    /// Follows quiche reference pattern for optimal performance
    ///
    /// # Errors
    ///
    /// Returns an error if the event loop fails, QUIC connection fails, or HTTP/3 operations fail.
    pub fn run(mut self) -> Result<(), HttpError> {
        let mut events = Events::with_capacity(1024);

        // Send initial handshake packet
        self.send_udp_packets()?;

        loop {
            // Calculate timeout for poll
            let timeout = self.quic_conn.timeout();

            // Poll for UDP events
            self.poll.poll(&mut events, timeout).map_err(|e| {
                HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                    "Event loop poll failed: {e}"
                )))
            })?;

            // Process events or handle timeout
            if events.is_empty() {
                // Timeout occurred
                self.quic_conn.on_timeout();
            } else {
                // Process UDP packets
                self.process_udp_packets()?;
            }

            // Check if connection is established and initialize HTTP/3
            if !self.is_established && self.quic_conn.is_established() {
                self.initialize_h3_connection()?;
                self.is_established = true;
            }

            // Process pending requests if HTTP/3 is ready
            if self.is_established {
                self.process_pending_requests();

                // Process HTTP/3 events
                if self.h3_conn.is_some() {
                    self.process_h3_events()?;
                }
            }

            // Send outgoing UDP packets
            self.send_udp_packets()?;

            // Check for connection close
            if self.quic_conn.is_closed() {
                break;
            }

            // Clear events for next iteration
            events.clear();
        }

        Ok(())
    }

    /// Process incoming UDP packets
    #[inline]
    fn process_udp_packets(&mut self) -> Result<(), HttpError> {
        loop {
            match self.socket.recv_from(&mut self.read_buf) {
                Ok((len, from)) => {
                    if from != self.peer_addr {
                        continue; // Ignore packets from unexpected sources
                    }

                    let recv_info = quiche::RecvInfo {
                        to: self.local_addr,
                        from,
                    };

                    // Process packet with QUIC
                    match self.quic_conn.recv(&mut self.read_buf[..len], recv_info) {
                        Ok(_) => {} // Packet processed successfully
                        Err(quiche::Error::Done) => break,
                        Err(e) => {
                            tracing::warn!(
                                target: "quyc::protocols::h3::manager",
                                error = %e,
                                "QUIC packet processing failed"
                            );
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    // No more packets available
                    break;
                }
                Err(e) => {
                    return Err(HttpError::new(Kind::Connect)
                        .with(std::io::Error::other(format!("UDP recv failed: {e}"))));
                }
            }
        }

        Ok(())
    }

    /// Send outgoing UDP packets
    #[inline]
    fn send_udp_packets(&mut self) -> Result<(), HttpError> {
        loop {
            match self.quic_conn.send(&mut *self.write_buf) {
                Ok((write_len, send_info)) => {
                    // Send UDP packet
                    match self
                        .socket
                        .send_to(&self.write_buf[..write_len], send_info.to)
                    {
                        Ok(_) => {} // Packet sent successfully
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            // Socket buffer full, will retry later
                            break;
                        }
                        Err(e) => {
                            return Err(HttpError::new(Kind::Connect)
                                .with(std::io::Error::other(format!("UDP send failed: {e}"))));
                        }
                    }
                }
                Err(quiche::Error::Done) => {
                    // No more packets to send
                    break;
                }
                Err(e) => {
                    return Err(HttpError::new(Kind::Connect)
                        .with(std::io::Error::other(format!("QUIC send failed: {e}"))));
                }
            }
        }

        Ok(())
    }

    /// Initialize HTTP/3 connection after QUIC handshake
    fn initialize_h3_connection(&mut self) -> Result<(), HttpError> {
        let h3_config = quiche::h3::Config::new().map_err(|e| {
            HttpError::new(Kind::Request).with(std::io::Error::other(format!(
                "H3 config creation failed: {e}"
            )))
        })?;

        let h3_conn = quiche::h3::Connection::with_transport(&mut self.quic_conn, &h3_config)
            .map_err(|e| {
                HttpError::new(Kind::Connect).with(std::io::Error::other(format!(
                    "H3 connection creation failed: {e}"
                )))
            })?;

        self.h3_conn = Some(h3_conn);

        tracing::debug!(
            target: "quyc::protocols::h3::manager",
            "HTTP/3 connection established"
        );

        Ok(())
    }

    /// Process pending requests from channel
    fn process_pending_requests(&mut self) {
        // Process all available requests without blocking
        loop {
            match self.request_rx.try_recv() {
                Ok(request) => {
                    self.send_h3_request(request);
                }
                Err(TryRecvError::Empty) => {
                    // No more requests available
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    // Channel closed - initiate connection shutdown
                    let _ = self.quic_conn.close(true, 0x100, b"client shutdown");
                    break;
                }
            }
        }
    }

    /// Send HTTP/3 request
    fn send_h3_request(&mut self, request: H3Request) {
        let Some(h3_conn) = &mut self.h3_conn else {
            // Send error to response channel
            let _ = request.response_tx.send(Err(HttpError::new(Kind::Connect)
                .with(std::io::Error::other("HTTP/3 connection not ready"))));
            return;
        };

        // Create HTTP/3 headers
        let mut h3_headers = Vec::with_capacity(request.headers.len() + 4);

        // Add pseudo-headers
        h3_headers.push(quiche::h3::Header::new(
            b":method",
            request.method.as_str().as_bytes(),
        ));
        h3_headers.push(quiche::h3::Header::new(
            b":scheme",
            request.uri.scheme().as_bytes(),
        ));

        if let Some(host) = request.uri.host_str() {
            let authority = if let Some(port) = request.uri.port() {
                format!("{host}:{port}")
            } else {
                host.to_string()
            };
            h3_headers.push(quiche::h3::Header::new(b":authority", authority.as_bytes()));
        }

        let path = request.uri.path();
        let path_with_query = if let Some(query) = request.uri.query() {
            format!("{path}?{query}")
        } else {
            path.to_string()
        };
        h3_headers.push(quiche::h3::Header::new(
            b":path",
            path_with_query.as_bytes(),
        ));

        // Add regular headers
        for (name, value) in &request.headers {
            let name_str = name.as_str().to_lowercase();
            // Skip HTTP/1.1-specific headers
            if name_str != "connection"
                && name_str != "transfer-encoding"
                && name_str != "upgrade"
                && name_str != "http2-settings"
            {
                h3_headers.push(quiche::h3::Header::new(
                    name.as_str().as_bytes(),
                    value.as_bytes(),
                ));
            }
        }

        // Send request headers
        let stream_id =
            match h3_conn.send_request(&mut self.quic_conn, &h3_headers, request.body.is_empty()) {
                Ok(id) => id,
                Err(e) => {
                    let _ = request
                        .response_tx
                        .send(Err(HttpError::new(Kind::Request).with(
                            std::io::Error::other(format!("H3 send_request failed: {e}")),
                        )));
                    return;
                }
            };

        // Send body if present
        if !request.body.is_empty()
            && let Err(e) = h3_conn.send_body(&mut self.quic_conn, stream_id, &request.body, true)
        {
            let _ = request.response_tx.send(Err(HttpError::new(Kind::Request)
                .with(std::io::Error::other(format!("H3 send_body failed: {e}")))));
            return;
        }

        // Track stream
        self.active_streams.insert(
            stream_id,
            StreamState {
                response_tx: request.response_tx,
                created_at: Instant::now(),
                headers_received: false,
                finished: false,
            },
        );

        // Update stream ID for next request
        self.next_stream_id += 2;
    }

    /// Process HTTP/3 events
    fn process_h3_events(&mut self) -> Result<(), HttpError> {
        loop {
            let poll_result = match &mut self.h3_conn {
                Some(h3_conn) => h3_conn.poll(&mut self.quic_conn),
                None => return Ok(()),
            };

            match poll_result {
                Ok((stream_id, event)) => {
                    // Handle the event without borrowing self mutably again
                    if let Some(stream_state) = self.active_streams.get(&stream_id) {
                        match event {
                            quiche::h3::Event::Headers {
                                list,
                                more_frames: _,
                            } => {
                                // Process headers
                                let status_code = list
                                    .iter()
                                    .find(|h| h.name() == b":status")
                                    .and_then(|h| std::str::from_utf8(h.value()).ok())
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(500);

                                let mut headers = http::HeaderMap::new();
                                for header in &list {
                                    if let (Ok(name), Ok(value)) = (
                                        std::str::from_utf8(header.name()),
                                        std::str::from_utf8(header.value()),
                                    ) && !name.starts_with(':')
                                        && let (Ok(header_name), Ok(header_value)) = (
                                            http::HeaderName::from_bytes(name.as_bytes()),
                                            http::HeaderValue::from_str(value),
                                        )
                                    {
                                        headers.insert(header_name, header_value);
                                    }
                                }

                                let chunk = crate::http::HttpChunk::Headers(
                                    http::StatusCode::from_u16(status_code)
                                        .unwrap_or(http::StatusCode::INTERNAL_SERVER_ERROR),
                                    headers,
                                );
                                let _ = stream_state.response_tx.send(Ok(chunk));
                            }
                            quiche::h3::Event::Data => {
                                // Read body data
                                if let Some(h3_conn) = &mut self.h3_conn {
                                    let mut body_buf = [0u8; 4096];
                                    match h3_conn.recv_body(
                                        &mut self.quic_conn,
                                        stream_id,
                                        &mut body_buf,
                                    ) {
                                        Ok(len) => {
                                            let chunk = crate::http::HttpChunk::Data(
                                                Bytes::copy_from_slice(&body_buf[..len]),
                                            );
                                            let _ = stream_state.response_tx.send(Ok(chunk));
                                        }
                                        Err(quiche::h3::Error::Done) => {
                                            // No more body data available
                                        }
                                        Err(e) => {
                                            let error = crate::protocols::h3::connection::error_mapping::map_h3_error(e);
                                            let _ = stream_state.response_tx.send(Err(error));
                                        }
                                    }
                                }
                            }
                            quiche::h3::Event::Finished => {
                                // Stream finished
                                let chunk = crate::http::HttpChunk::End;
                                let _ = stream_state.response_tx.send(Ok(chunk));
                                self.active_streams.remove(&stream_id);
                            }
                            quiche::h3::Event::Reset(_) => {
                                // Stream reset
                                let error = HttpError::new(Kind::Request)
                                    .with(std::io::Error::other("HTTP/3 stream reset"));
                                let _ = stream_state.response_tx.send(Err(error));
                                self.active_streams.remove(&stream_id);
                            }
                            _ => {
                                // Other events - log and continue
                                tracing::debug!("Unhandled H3 event: {:?}", event);
                            }
                        }
                    }
                }
                Err(quiche::h3::Error::Done) => {
                    // No more events available
                    break;
                }
                Err(e) => {
                    tracing::error!(
                        target: "quyc::protocols::h3::manager",
                        error = %e,
                        "HTTP/3 event processing failed"
                    );

                    // Send error to all active streams
                    let error = HttpError::new(Kind::Request)
                        .with(std::io::Error::other(format!("H3 poll failed: {e}")));

                    for (_, stream_state) in self.active_streams.drain() {
                        let _ = stream_state.response_tx.send(Err(error.clone()));
                    }

                    return Err(error);
                }
            }
        }

        Ok(())
    }

    /// Handle individual HTTP/3 event
    fn handle_h3_event(&mut self, stream_id: u64, event: quiche::h3::Event) {
        // Check if stream exists first
        if !self.active_streams.contains_key(&stream_id) {
            // Event for unknown stream - ignore
            return;
        }

        match event {
            quiche::h3::Event::Headers { list, .. } => {
                // Parse response headers
                let mut status_code = http::StatusCode::OK;
                let mut headers_map = http::HeaderMap::new();

                for header in &list {
                    let name_bytes = header.name();
                    let value_bytes = header.value();

                    if name_bytes == b":status" {
                        if let Ok(status_str) = std::str::from_utf8(value_bytes)
                            && let Ok(status_u16) = status_str.parse::<u16>()
                            && let Ok(parsed_status) = http::StatusCode::from_u16(status_u16)
                        {
                            status_code = parsed_status;
                        }
                    } else if !name_bytes.starts_with(b":")
                        && let (Ok(name), Ok(value)) = (
                            http::HeaderName::from_bytes(name_bytes),
                            http::HeaderValue::from_bytes(value_bytes),
                        )
                    {
                        headers_map.insert(name, value);
                    }
                }

                // Send headers chunk - get mutable reference only when needed
                if let Some(stream_state) = self.active_streams.get_mut(&stream_id) {
                    let headers_chunk = HttpChunk::Headers(status_code, headers_map);
                    let _ = stream_state.response_tx.send(Ok(headers_chunk));
                    stream_state.headers_received = true;
                }
            }

            quiche::h3::Event::Data => {
                // Read body data
                let h3_conn = match self.h3_conn.as_mut() {
                    Some(conn) => conn,
                    None => {
                        tracing::error!("H3 connection is None during Data event processing");
                        return;
                    }
                };

                let mut buffer = vec![0; 4096];
                loop {
                    match h3_conn.recv_body(&mut self.quic_conn, stream_id, &mut buffer) {
                        Ok(len) => {
                            buffer.truncate(len);
                            let data_chunk = HttpChunk::Data(bytes::Bytes::from(buffer.clone()));
                            // Send data chunk - get mutable reference only when needed
                            if let Some(stream_state) = self.active_streams.get_mut(&stream_id) {
                                let _ = stream_state.response_tx.send(Ok(data_chunk));
                            }
                            buffer.resize(4096, 0);
                        }
                        Err(quiche::h3::Error::Done) => {
                            // No more data available
                            break;
                        }
                        Err(e) => {
                            let error = HttpError::new(Kind::Request)
                                .with(std::io::Error::other(format!("H3 recv_body failed: {e}")));
                            // Send error - get mutable reference only when needed
                            if let Some(stream_state) = self.active_streams.get_mut(&stream_id) {
                                let _ = stream_state.response_tx.send(Err(error));
                            }
                            break;
                        }
                    }
                }
            }

            quiche::h3::Event::Finished => {
                // Stream completed successfully - get mutable reference only when needed
                if let Some(stream_state) = self.active_streams.get_mut(&stream_id) {
                    let _ = stream_state.response_tx.send(Ok(HttpChunk::End));
                    stream_state.finished = true;
                }
            }

            quiche::h3::Event::Reset(error_code) => {
                // Stream was reset by peer - get mutable reference only when needed
                if let Some(stream_state) = self.active_streams.get_mut(&stream_id) {
                    let error = HttpError::new(Kind::Request).with(std::io::Error::other(format!(
                        "Stream reset by peer: code {error_code}"
                    )));
                    let _ = stream_state.response_tx.send(Err(error));
                    stream_state.finished = true;
                }
            }

            _ => {
                // Ignore other event types (PriorityUpdate, GoAway)
            }
        }

        // Clean up finished streams
        if let Some(stream_state) = self.active_streams.get(&stream_id)
            && stream_state.finished
        {
            self.active_streams.remove(&stream_id);
        }
    }

    /// Create quiche configuration from `H3Config`
    fn create_quiche_config(config: &H3Config) -> Result<quiche::Config, HttpError> {
        let mut quic_config = quiche::Config::new(quiche::PROTOCOL_VERSION).map_err(|e| {
            HttpError::new(Kind::Request).with(std::io::Error::other(format!(
                "QUIC config creation failed: {e}"
            )))
        })?;

        // Set transport parameters
        quic_config.set_initial_max_data(config.initial_max_data);
        quic_config.set_initial_max_streams_bidi(config.initial_max_streams_bidi);
        quic_config.set_initial_max_streams_uni(config.initial_max_streams_uni);
        quic_config
            .set_initial_max_stream_data_bidi_local(config.initial_max_stream_data_bidi_local);
        quic_config
            .set_initial_max_stream_data_bidi_remote(config.initial_max_stream_data_bidi_remote);
        quic_config.set_initial_max_stream_data_uni(config.initial_max_stream_data_uni);

        // Set idle timeout
        let timeout_ms = u64::try_from(config.max_idle_timeout.as_millis()).unwrap_or(u64::MAX);
        quic_config.set_max_idle_timeout(timeout_ms);

        // Set UDP payload size
        quic_config.set_max_recv_udp_payload_size(usize::from(config.max_udp_payload_size));
        quic_config.set_max_send_udp_payload_size(usize::from(config.max_udp_payload_size));

        // Enable early data if configured
        if config.enable_early_data {
            quic_config.enable_early_data();
        }

        // Set congestion control algorithm
        match config.congestion_control {
            CongestionControl::Cubic => {
                quic_config.set_cc_algorithm(quiche::CongestionControlAlgorithm::CUBIC);
            }
            CongestionControl::Reno => {
                quic_config.set_cc_algorithm(quiche::CongestionControlAlgorithm::Reno);
            }
            CongestionControl::Bbr => {
                quic_config.set_cc_algorithm(quiche::CongestionControlAlgorithm::BBR);
            }
            CongestionControl::BbrV2 => {
                quic_config.set_cc_algorithm(quiche::CongestionControlAlgorithm::BBR2);
            }
        }

        // Set HTTP/3 application protocol
        quic_config
            .set_application_protos(quiche::h3::APPLICATION_PROTOCOL)
            .map_err(|e| {
                HttpError::new(Kind::Request)
                    .with(std::io::Error::other(format!("Failed to set H3 ALPN: {e}")))
            })?;

        // Enable certificate verification
        quic_config.verify_peer(true);

        Ok(quic_config)
    }

    /// Generate connection ID using high-resolution timestamp
    fn generate_connection_id() -> quiche::ConnectionId<'static> {
        use std::time::SystemTime;

        let timestamp_nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();

        let timestamp = u64::try_from(timestamp_nanos).unwrap_or(u64::MAX);
        let id_bytes = timestamp.to_be_bytes();
        quiche::ConnectionId::from_vec(id_bytes.to_vec())
    }

    /// Resolve local address for UDP socket binding
    fn resolve_local_address(config: &H3Config, remote_addr: &SocketAddr) -> SocketAddr {
        use crate::protocols::strategy::IpVersion;
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

        // Use explicit local address if configured
        if let Some(addr) = config.local_bind_address {
            return addr;
        }

        // Dynamic resolution based on remote address family and preferences
        let local_ip = match (remote_addr.ip(), config.preferred_ip_version) {
            (IpAddr::V4(_), IpVersion::V4 | IpVersion::Dual) | (IpAddr::V6(_), IpVersion::V4) => {
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            }
            (IpAddr::V4(_), IpVersion::V6) | (IpAddr::V6(_), IpVersion::V6 | IpVersion::Dual) => {
                IpAddr::V6(Ipv6Addr::UNSPECIFIED)
            }
        };

        SocketAddr::new(local_ip, 0)
    }
}
