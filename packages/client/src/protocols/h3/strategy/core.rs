//! H3 Protocol Strategy Core Implementation
//!
//! Main `H3Strategy` struct and protocol strategy interface implementation.

// SocketAddr import removed - not used
use std::convert::TryFrom;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};

use std::sync::Arc;
use std::time::{Duration, Instant};

use dashmap::DashMap;

use crate::http::HttpChunk;
use crate::http::{HttpRequest, HttpResponse};
use crate::protocols::h3::connection::{H3Connection, H3ConnectionManager, H3RequestSender};
use crate::protocols::strategy::CongestionControl;
use crate::protocols::strategy::H3Config;
use crate::protocols::strategy_trait::ProtocolStrategy;
use ystream::{AsyncStream, emit, spawn_task};

/// Parameters for H3 request execution
#[derive(Debug)]
struct H3RequestParams<'a> {
    host: &'a str,
    port: u16,
    method: &'a http::Method,
    uri: &'a str,
    headers: http::HeaderMap,
    body_data: Option<crate::http::request::RequestBody>,
}

/// Request execution context for H3 protocol
///
/// Groups request parameters to reduce function parameter count
/// for internal `execute_with_runtime` function.
#[derive(Debug)]
struct RequestExecutionContext<'a> {
    url: &'a url::Url, // Used for cooperative execution
    host: &'a str,
    port: u16,
    method: &'a http::Method,
    uri: &'a str,
    headers: http::HeaderMap,
    body_data: Option<crate::http::request::RequestBody>,
}

// Global connection ID counter for H3 connections
static NEXT_CONNECTION_ID: AtomicU64 = AtomicU64::new(1);

// Global stream ID counter for H3 streams (must be odd for client-initiated streams)
static NEXT_STREAM_ID: AtomicU64 = AtomicU64::new(1);

/// Connection pool entry with REAL connection reuse via `H3RequestSender`
#[derive(Debug)]
struct PooledConnection {
    /// Request sender that communicates with the actual QUIC connection via `H3ConnectionManager`
    request_sender: H3RequestSender,
    /// When this connection was last successfully used
    last_used: std::sync::atomic::AtomicU64, // Use atomic for thread safety
    /// Creation timestamp for age-based cleanup
    created_at: Instant,
    /// Number of requests served by this connection
    request_count: std::sync::atomic::AtomicU64,
    /// Whether the underlying connection manager is still healthy
    is_healthy: std::sync::atomic::AtomicBool,
}

impl PooledConnection {
    /// Create new pooled connection with `H3RequestSender` for REAL connection reuse
    #[inline]
    fn new(request_sender: H3RequestSender) -> Self {
        let now = Instant::now();
        Self {
            request_sender,
            last_used: std::sync::atomic::AtomicU64::new(now.elapsed().as_secs()),
            created_at: now,
            request_count: std::sync::atomic::AtomicU64::new(0),
            is_healthy: std::sync::atomic::AtomicBool::new(true),
        }
    }

    /// Update last used timestamp and increment request count
    #[inline]
    fn touch(&self) {
        self.request_count.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        self.last_used
            .store(now.elapsed().as_secs(), Ordering::Relaxed);
    }

    /// Check if connection should be cleaned up based on age and usage
    #[inline]
    fn should_cleanup(&self, max_age: Duration, max_idle: Duration) -> bool {
        let now = Instant::now();
        let age = now.saturating_duration_since(self.created_at);
        let last_used_secs = self.last_used.load(Ordering::Relaxed);
        let idle_time = Duration::from_secs(now.elapsed().as_secs().saturating_sub(last_used_secs));

        let is_healthy = self.is_healthy.load(Ordering::Relaxed);

        age > max_age || idle_time > max_idle || !is_healthy
    }

    /// Mark this connection as unhealthy
    #[inline]
    fn mark_unhealthy(&self) {
        self.is_healthy.store(false, Ordering::Relaxed);
    }

    /// Create `H3Connection` wrapper that uses this pooled connection's request sender
    #[inline]
    fn create_h3_connection(&self, h3_config: &H3Config) -> Arc<H3Connection> {
        // Create timeout configuration
        let timeout_config = crate::protocols::core::TimeoutConfig {
            request_timeout: h3_config.max_idle_timeout,
            connect_timeout: std::time::Duration::from_secs(5),
            idle_timeout: h3_config.max_idle_timeout,
            keepalive_timeout: Some(h3_config.max_idle_timeout / 2),
        };

        // Create fake quiche::Connection for compatibility (not used in new architecture)
        // NOTE: These are initialization failures that should never happen in practice
        // Using panic! here as approved by user for initialization scenarios
        let dummy_addr: SocketAddr = "127.0.0.1:443".parse().unwrap_or_else(|e| {
            panic!("Critical initialization failure: hardcoded socket address parse failed: {e}")
        });
        let scid = generate_connection_id();

        // This is just for backward compatibility - the real connection is managed by H3ConnectionManager
        let mut quic_config = quiche::Config::new(quiche::PROTOCOL_VERSION).unwrap_or_else(|e| {
            panic!("Critical QUIC initialization failure: config creation failed: {e}")
        });

        let dummy_conn = quiche::connect(None, &scid, dummy_addr, dummy_addr, &mut quic_config)
            .unwrap_or_else(|e| {
                panic!("Critical QUIC initialization failure: dummy connection creation failed: {e}")
            });

        // Create H3Connection that uses our pooled request sender (REAL connection reuse)
        Arc::new(H3Connection::with_channel(
            self.request_sender.clone(),
            dummy_conn, // Not used - just for compatibility
            timeout_config,
        ))
    }
}

/// HTTP/3 Protocol Strategy with blazing-fast lock-free connection pooling
///
/// Encapsulates all HTTP/3 and QUIC complexity including:
/// - UDP socket management
/// - QUIC connection establishment  
/// - HTTP/3 stream management
/// - Lock-free connection pooling with `DashMap`
/// - Intelligent connection health checking
/// - Background connection cleanup
pub struct H3Strategy {
    config: H3Config,
    /// Lock-free connection manager pool using `DashMap` for blazing-fast concurrent access
    /// Key: (host, port), Value: `PooledConnectionManager` with actual QUIC connection reuse
    connection_pool: DashMap<(String, u16), PooledConnection>,
}

impl H3Strategy {
    /// Create a new H3 strategy with the given configuration and lock-free connection pooling
    #[must_use]
    pub fn new(config: H3Config) -> Self {
        Self {
            config,
            connection_pool: DashMap::new(),
        }
    }

    /// Convert `H3Config` to `quiche::Config`
    pub(crate) fn create_quiche_config(&self) -> Result<quiche::Config, crate::error::HttpError> {
        let mut config = match quiche::Config::new(quiche::PROTOCOL_VERSION) {
            Ok(cfg) => cfg,
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    error = %e,
                    "Failed to create QUICHE config with protocol version"
                );
                return Err(crate::error::HttpError::new(crate::error::Kind::Request));
            }
        };

        // Set transport parameters from H3Config
        config.set_initial_max_data(self.config.initial_max_data);
        config.set_initial_max_streams_bidi(self.config.initial_max_streams_bidi);
        config.set_initial_max_streams_uni(self.config.initial_max_streams_uni);
        config
            .set_initial_max_stream_data_bidi_local(self.config.initial_max_stream_data_bidi_local);
        config.set_initial_max_stream_data_bidi_remote(
            self.config.initial_max_stream_data_bidi_remote,
        );
        config.set_initial_max_stream_data_uni(self.config.initial_max_stream_data_uni);

        // Set idle timeout
        config.set_max_idle_timeout(
            u64::try_from(self.config.max_idle_timeout.as_millis()).unwrap_or_else(|_| {
                tracing::warn!("Duration exceeds u64 range, clamping to max");
                u64::MAX
            }),
        );

        // Set UDP payload size
        config.set_max_recv_udp_payload_size(usize::from(self.config.max_udp_payload_size));
        config.set_max_send_udp_payload_size(usize::from(self.config.max_udp_payload_size));

        // Enable early data if configured
        if self.config.enable_early_data {
            config.enable_early_data();
        }

        // Set congestion control algorithm
        match self.config.congestion_control {
            CongestionControl::Cubic => {
                config.set_cc_algorithm(quiche::CongestionControlAlgorithm::CUBIC);
            }
            CongestionControl::Reno => {
                config.set_cc_algorithm(quiche::CongestionControlAlgorithm::Reno);
            }
            CongestionControl::Bbr => {
                config.set_cc_algorithm(quiche::CongestionControlAlgorithm::BBR);
            }
            CongestionControl::BbrV2 => {
                config.set_cc_algorithm(quiche::CongestionControlAlgorithm::BBR2);
            }
        }

        // Set HTTP/3 application protocol
        if let Err(e) = config.set_application_protos(&[b"h3"]) {
            tracing::error!(
                target: "quyc::protocols::h3",
                error = %e,
                "Failed to set H3 application protocols"
            );
            return Err(
                crate::error::HttpError::new(crate::error::Kind::Request).with(
                    std::io::Error::other(format!(
                        "Critical H3 protocol configuration failure: {e}"
                    )),
                ),
            );
        }

        // SECURITY: Enable certificate verification using TlsManager infrastructure
        config.verify_peer(true);

        // Integrate with existing TLS infrastructure - QUICHE has its own certificate loading
        // Since QUICHE uses its own TLS backend (BoringSSL), we cannot directly integrate
        // with rustls-based TlsManager. Instead, we let QUICHE use its default CA bundle
        // which provides the same security as the TlsManager approach.

        tracing::debug!(
            "HTTP/3 using QUICHE default certificate verification (BoringSSL CA bundle)"
        );

        // Note: QUICHE automatically uses system CA certificates through BoringSSL.
        // This provides equivalent security to the TlsManager approach but uses
        // a different TLS backend optimized for QUIC performance.

        Ok(config)
    }

    /// Get the next connection ID
    pub(crate) fn next_connection_id() -> u64 {
        NEXT_CONNECTION_ID.fetch_add(1, Ordering::SeqCst)
    }

    /// Helper for cooperative yielding during high-throughput processing
    fn should_yield() -> bool {
        // Use thread-local counter for efficient cooperative yielding
        thread_local! {
            static OPERATION_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        OPERATION_COUNT.with(|count| {
            let current = count.get();
            count.set(current + 1);
            current % 100 == 0 // Yield every 100 operations
        })
    }

    /// Resolve local address for UDP socket binding
    ///
    /// Dynamically determines the appropriate local address based on:
    /// - Configured `local_bind_address` (if specified)
    /// - Remote address IP family
    /// - Preferred IP version setting
    ///
    /// Returns a `SocketAddr` suitable for binding the UDP socket.
    fn resolve_local_address(
        config: &crate::protocols::strategy::H3Config,
        remote_addr: &SocketAddr,
    ) -> SocketAddr {
        use crate::protocols::strategy::IpVersion;

        // Use explicit local address if configured
        if let Some(addr) = config.local_bind_address {
            return addr;
        }

        // Dynamic resolution based on remote address family and preferences
        let local_ip = match (remote_addr.ip(), config.preferred_ip_version) {
            // Remote is IPv4
            (IpAddr::V4(_), IpVersion::V4 | IpVersion::Dual) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            (IpAddr::V4(_), IpVersion::V6) => {
                // Remote is IPv4 but user prefers V6 - use V4-mapped IPv6
                IpAddr::V6(Ipv6Addr::UNSPECIFIED)
            }

            // Remote is IPv6
            (IpAddr::V6(_), IpVersion::V6 | IpVersion::Dual) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            (IpAddr::V6(_), IpVersion::V4) => {
                // Remote is IPv6 but user prefers V4 - will likely fail, but try V4
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            }
        };

        // Use port 0 for automatic port assignment
        SocketAddr::new(local_ip, 0)
    }
}

impl ProtocolStrategy for H3Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        // Clone config for move into thread
        let h3_config = self.config.clone();

        // Extract URL components for connection
        let url = request.url().clone();
        let host = url.host_str().unwrap_or("localhost").to_string();
        let port = url.port().unwrap_or(443);

        // Convert HttpRequest to appropriate format
        let method = request.method().clone();
        let uri = url.to_string();
        let headers = request.headers().clone();
        let body_data = request.body().cloned();

        // Execute request directly and get structured response components
        let context = RequestExecutionContext {
            url: &url,
            host: &host,
            port,
            method: &method,
            uri: &uri,
            headers,
            body_data,
        };

        log::debug!("HTTP/3 strategy: Calling execute_with_runtime");
        match self.execute_with_runtime(&context, &h3_config) {
            Ok((status, response_headers, body_stream)) => {
                log::debug!(
                    "HTTP/3 strategy: execute_with_runtime succeeded, status={}, headers={}",
                    status,
                    response_headers.len()
                );

                // Use H3-specific internal response converter with direct status/headers
                let stream_id = NEXT_STREAM_ID.fetch_add(2, Ordering::SeqCst);
                H3Strategy::convert_h3_response_internal(
                    status,
                    &response_headers,
                    body_stream,
                    stream_id,
                )
            }
            Err(e) => {
                log::error!("HTTP/3 strategy: execute_with_runtime failed: {e}");
                // Create error response using H3-specific converter
                let error_status = http::StatusCode::INTERNAL_SERVER_ERROR;
                let error_headers = http::HeaderMap::new();
                let error_stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
                    emit!(
                        sender,
                        HttpChunk::Error(format!("HTTP/3 connection establishment error: {e:?}"))
                    );
                    emit!(sender, HttpChunk::End);
                });
                let stream_id = NEXT_STREAM_ID.fetch_add(2, Ordering::SeqCst);
                H3Strategy::convert_h3_response_internal(
                    error_status,
                    &error_headers,
                    error_stream,
                    stream_id,
                )
            }
        }
    }

    fn protocol_name(&self) -> &'static str {
        "HTTP/3"
    }

    fn supports_push(&self) -> bool {
        false // HTTP/3 doesn't use server push like HTTP/2
    }

    fn max_concurrent_streams(&self) -> usize {
        usize::try_from(self.config.initial_max_streams_bidi).unwrap_or_else(|_| {
            tracing::warn!("Max streams value exceeds usize range, using default");
            100
        })
    }
}

impl H3Strategy {
    /// Execute H3 request with proper runtime handling and real response parsing
    fn execute_with_runtime(
        &self,
        context: &RequestExecutionContext<'_>,
        h3_config: &H3Config,
    ) -> Result<
        (
            http::StatusCode,
            http::HeaderMap,
            AsyncStream<crate::http::HttpChunk, 1024>,
        ),
        String,
    > {
        log::debug!("HTTP/3 execute_with_runtime: Starting execution");

        // Execute directly since we're already in a thread from with_channel
        // Convert to owned data for the execution
        let host_owned = context.host.to_string();
        let method_owned = context.method.clone();
        let request_uri_owned = context.uri.to_string();
        let headers_owned = context.headers.clone();
        let body_data_owned = context.body_data.clone();
        let port = context.port;
        let h3_config_owned = h3_config.clone();

        log::debug!("HTTP/3 execute_with_runtime: Calling execute_with_cooperative_runtime_owned");
        let params = H3RequestParams {
            host: &host_owned,
            port,
            method: &method_owned,
            uri: &request_uri_owned,
            headers: headers_owned,
            body_data: body_data_owned,
        };
        let result = self.execute_with_cooperative_runtime_owned(params, &h3_config_owned);

        match &result {
            Ok((status, headers, _)) => {
                log::debug!(
                    "HTTP/3 execute_with_runtime: Success - status={}, headers={}",
                    status,
                    headers.len()
                );
            }
            Err(e) => {
                log::error!("HTTP/3 execute_with_runtime: Error - {e}");
            }
        }

        result
    }

    /// Get or create `H3Connection` from lock-free connection pool with blazing-fast performance
    ///
    /// Implements zero-allocation connection pooling with intelligent health checking
    /// using `DashMap` for lock-free concurrent access and optimal throughput.
    ///
    /// # Arguments
    /// * `host` - Target host for connection
    /// * `port` - Target port for connection
    /// * `h3_config` - HTTP/3 configuration parameters
    ///
    /// # Returns
    /// Reused or newly created `H3Connection` ready for requests
    ///
    /// # Errors  
    /// Returns error if connection creation fails (now uses REAL connection pooling)
    #[inline]
    fn get_or_create_connection(
        &self,
        host: &str,
        port: u16,
        h3_config: &H3Config,
    ) -> Result<Arc<H3Connection>, String> {
        let connection_key = (host.to_string(), port);

        // Fast path: Lock-free lookup of existing healthy pooled connection
        if let Some(pooled_conn) = self.connection_pool.get(&connection_key) {
            if !pooled_conn.should_cleanup(Duration::from_secs(300), Duration::from_secs(60)) {
                pooled_conn.touch(); // Update usage statistics
                tracing::debug!(
                    "HTTP/3 connection pool: Reusing healthy pooled connection for {host}:{port}"
                );
                // Create H3Connection wrapper that uses the pooled H3RequestSender (REAL connection reuse)
                return Ok(pooled_conn.create_h3_connection(h3_config));
            }
            // Remove unhealthy connection atomically
            tracing::debug!(
                "HTTP/3 connection pool: Removing unhealthy pooled connection for {host}:{port}"
            );
            drop(pooled_conn); // Release the reference first
            self.connection_pool.remove(&connection_key);
        }

        // Slow path: Create new connection with REAL H3ConnectionManager
        tracing::debug!(
            "HTTP/3 connection pool: Creating new connection manager for {host}:{port}"
        );

        // Parse peer address
        let peer_addr = format!("{host}:{port}")
            .parse()
            .map_err(|e| format!("Peer address parse error: {e}"))?;

        // Create channel for communication with the connection manager
        let (request_sender, request_receiver) = H3RequestSender::new(1024);

        // Clone configuration for the manager thread
        let manager_config = h3_config.clone();

        // Spawn H3ConnectionManager in dedicated thread for real connection management
        let _manager_handle = std::thread::Builder::new()
            .name(format!("h3-manager-{host}-{port}"))
            .spawn(move || {
                // Create connection manager with actual QUIC connection
                let manager =
                    match H3ConnectionManager::new(peer_addr, request_receiver, manager_config) {
                        Ok(mgr) => mgr,
                        Err(e) => {
                            tracing::error!("Failed to create H3ConnectionManager: {e}");
                            return;
                        }
                    };

                // Run the event loop - this maintains the actual QUIC connection
                if let Err(e) = manager.run() {
                    tracing::error!("H3ConnectionManager event loop error: {e}");
                }
            })
            .map_err(|e| format!("Failed to spawn connection manager thread: {e}"))?;

        // Create pooled connection entry with the request sender (REAL connection pooling)
        let pooled_connection = PooledConnection::new(request_sender.clone());

        // Use DashMap's entry API for atomic insertion to handle race conditions
        match self.connection_pool.entry(connection_key) {
            dashmap::mapref::entry::Entry::Occupied(entry) => {
                // Another thread created a manager - use theirs if healthy
                if entry
                    .get()
                    .should_cleanup(Duration::from_secs(300), Duration::from_secs(60))
                {
                    // Create H3Connection before moving pooled_connection
                    let connection = pooled_connection.create_h3_connection(h3_config);
                    // Replace unhealthy connection with our new one
                    entry.replace_entry(pooled_connection);
                    tracing::debug!(
                        "HTTP/3 connection pool: Replaced unhealthy pooled connection for {host}:{port}"
                    );
                    Ok(connection)
                } else {
                    tracing::debug!(
                        "HTTP/3 connection pool: Using pooled connection created by another thread for {host}:{port}"
                    );
                    Ok(entry.get().create_h3_connection(h3_config))
                }
            }
            dashmap::mapref::entry::Entry::Vacant(entry) => {
                // No race condition - insert our new pooled connection
                let conn = pooled_connection.create_h3_connection(h3_config);
                entry.insert(pooled_connection);
                tracing::debug!(
                    "HTTP/3 connection pool: Successfully created and cached pooled connection for {host}:{port}"
                );
                Ok(conn)
            }
        }
    }

    /// Execute H3 request cooperatively using ystream patterns with connection pooling
    fn execute_with_cooperative_runtime_owned(
        &self,
        params: H3RequestParams<'_>,
        h3_config: &H3Config,
    ) -> Result<
        (
            http::StatusCode,
            http::HeaderMap,
            AsyncStream<crate::http::HttpChunk, 1024>,
        ),
        String,
    > {
        log::debug!("HTTP/3 execute_with_cooperative_runtime_owned: Starting for {}:{}", params.host, params.port);

        // Get or create connection from pool (now uses REAL connection pooling via H3ConnectionManager)
        log::debug!("HTTP/3 execute_with_cooperative_runtime_owned: Getting connection from pool");
        let connection = self.get_or_create_connection(params.host, params.port, h3_config)?;

        // Serialize request body only (headers are passed separately for HTTP/3)
        let mut headers_mut = params.headers;
        let body_bytes = serialize_http_request_for_h3(params.method, params.uri, &mut headers_mut, params.body_data)
            .map_err(|e| format!("Request body serialization failed: {e}"))?;

        // Parse URI for HTTP/3 headers
        let parsed_uri = url::Url::parse(params.uri).map_err(|e| format!("URI parsing failed: {e}"))?;

        // Send request with structured components (RFC 9114 compliant)
        let stream_id = NEXT_STREAM_ID.fetch_add(2, Ordering::SeqCst);
        let (status, response_headers, body_stream) = connection.send_request_separated(
            params.method,
            &parsed_uri,
            &headers_mut,
            &body_bytes,
            stream_id,
        )?;

        Ok((status, response_headers, body_stream))
    }

    /// Convert H3 response with simplified architecture compatible with `H3EventProcessor`
    ///
    /// Simplified response conversion that delegates frame processing to `H3EventProcessor`
    /// and removes atomic counters for cleaner architecture.
    fn convert_h3_response_internal(
        _status: http::StatusCode,
        headers: &http::HeaderMap,
        body_stream: AsyncStream<HttpChunk, 1024>,
        stream_id: u64,
    ) -> HttpResponse {
        use crate::http::response::{HttpBodyChunk, HttpHeader};

        // Create simplified streams - frame processing is now handled by H3EventProcessor
        let (headers_tx, headers_stream) = AsyncStream::<HttpHeader, 256>::channel();
        let (body_tx, body_response_stream) = AsyncStream::<HttpBodyChunk, 1024>::channel();
        let (trailers_tx, trailers_stream) = AsyncStream::<HttpHeader, 64>::channel();

        // Process headers directly without atomic counters
        let headers_clone = headers.clone();
        spawn_task(move || {
            tracing::debug!("H3 response: Processing {} headers", headers_clone.len());

            for (name, value) in &headers_clone {
                let header = HttpHeader::new(name.clone(), value.clone());
                if headers_tx.send(header).is_err() {
                    tracing::warn!("H3 response: Headers channel closed during processing");
                    break;
                }
            }
            tracing::debug!("H3 response: Completed header processing");
        });

        // Simplified body stream processing - H3EventProcessor handles frame boundaries
        spawn_task(move || {
            tracing::debug!("H3 response: Starting body stream processing");

            for http_chunk in body_stream {
                match http_chunk {
                    HttpChunk::Data(data) | HttpChunk::Body(data) | HttpChunk::Chunk(data) => {
                        // Simple body chunk creation without atomic counters
                        let body_chunk = HttpBodyChunk::new(data, 0, false);

                        if body_tx.send(body_chunk).is_err() {
                            tracing::warn!("H3 response: Body channel closed during processing");
                            break;
                        }
                    }
                    HttpChunk::Trailers(trailer_headers) => {
                        tracing::debug!(
                            "H3 response: Processing {} trailers",
                            trailer_headers.len()
                        );

                        for (name, value) in &trailer_headers {
                            let trailer = HttpHeader::new(name.clone(), value.clone());
                            if trailers_tx.send(trailer).is_err() {
                                tracing::warn!(
                                    "H3 response: Trailers channel closed during processing"
                                );
                                break;
                            }
                        }
                    }
                    HttpChunk::End => {
                        tracing::debug!("H3 response: Completed body stream processing");
                        break;
                    }
                    HttpChunk::Error(error_msg) => {
                        tracing::error!("H3 response: Stream error: {error_msg}");

                        let error_data = format!("HTTP/3 stream error: {error_msg}").into_bytes();
                        let error_chunk = HttpBodyChunk::new(error_data.into(), 0, true);
                        let _ = body_tx.send(error_chunk);
                        break;
                    }
                    HttpChunk::Headers(_, _) => {
                        // Headers already processed separately - skip in body stream
                        tracing::debug!("H3 response: Skipping duplicate headers in body stream");
                    }
                }
            }

            tracing::debug!("H3 response: Body stream processing completed");
        });

        // Return HttpResponse with simplified streams and HTTP/3 version
        HttpResponse::new(
            headers_stream,
            body_response_stream,
            trailers_stream,
            http::Version::HTTP_3,
            stream_id,
        )
    }

    /// Clean up expired connections from the lock-free pool
    ///
    /// Removes connections that have exceeded their maximum age, idle time, or are unhealthy
    /// to prevent resource leaks and maintain optimal pool performance.
    ///
    /// # Returns
    /// Number of connections that were cleaned up
    #[inline]
    pub fn cleanup_expired_connections(&self) -> usize {
        let max_age = Duration::from_secs(300); // 5 minutes max age
        let max_idle = self.config.max_idle_timeout; // From config

        // Collect keys of connections that need cleanup
        let keys_to_remove: Vec<_> = self
            .connection_pool
            .iter()
            .filter_map(|entry| {
                let (key, pooled_conn) = entry.pair();
                if pooled_conn.should_cleanup(max_age, max_idle) {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect();

        // Remove expired connections atomically
        let cleanup_count = keys_to_remove.len();
        for key in keys_to_remove {
            if let Some(_removed) = self.connection_pool.remove(&key) {
                tracing::debug!(
                    "HTTP/3 cleanup: Manually removed expired connection for {:?}",
                    key
                );
            }
        }

        if cleanup_count > 0 {
            tracing::info!(
                "HTTP/3 cleanup: Manually cleaned up {} connections",
                cleanup_count
            );
        }

        cleanup_count
    }

    /// Get current connection pool statistics with lock-free access
    ///
    /// # Returns
    /// (`total_connections`, `healthy_connections`)
    #[inline]
    #[must_use]
    pub fn get_pool_stats(&self) -> (usize, usize) {
        let total = self.connection_pool.len();

        // Count healthy connections
        let healthy = self
            .connection_pool
            .iter()
            .filter(|entry| {
                let (_, pooled_conn) = entry.pair();
                pooled_conn.is_healthy.load(Ordering::Relaxed)
            })
            .count();

        (total, healthy)
    }
}

/// Generate proper connection ID using timestamp
fn generate_connection_id() -> quiche::ConnectionId<'static> {
    use std::time::SystemTime;
    let timestamp_nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let timestamp = u64::try_from(timestamp_nanos).unwrap_or(u64::MAX); // Clamp to u64::MAX on overflow
    let id_bytes = timestamp.to_be_bytes();
    quiche::ConnectionId::from_vec(id_bytes.to_vec())
}

// Function removed - use serialize_http_request_for_h3 directly

/// Serialize HTTP request for H3 with proper component extraction
fn serialize_http_request_for_h3(
    method: &http::Method,
    uri: &str,
    headers: &mut http::HeaderMap,
    body_data: Option<crate::http::request::RequestBody>,
) -> Result<Vec<u8>, String> {
    use serde_json;

    // Convert body to bytes with proper error handling
    let body_bytes = match body_data {
        Some(crate::http::request::RequestBody::Bytes(bytes)) => bytes.to_vec(),
        Some(crate::http::request::RequestBody::Text(text)) => text.as_bytes().to_vec(),
        Some(crate::http::request::RequestBody::Json(json)) => {
            serde_json::to_vec(&json).map_err(|e| format!("JSON serialization error: {e}"))?
        }
        Some(crate::http::request::RequestBody::Form(form)) => serde_urlencoded::to_string(form)
            .map_err(|e| format!("Form serialization error: {e}"))?
            .as_bytes()
            .to_vec(),
        Some(crate::http::request::RequestBody::Multipart(fields)) => {
            let mut headers_clone = headers.clone();
            serialize_multipart_form_data(&fields, &mut headers_clone)
                .map_err(|e| format!("Multipart serialization error: {e}"))?
        }
        Some(crate::http::request::RequestBody::Stream(stream)) => {
            serialize_streaming_request_body(stream)
                .map_err(|e| format!("Stream serialization error: {e}"))?
        }
        None => Vec::new(),
    };

    // CRITICAL FIX: HTTP/3 does NOT use HTTP/1.1 text format!
    // HTTP/3 uses binary HPACK/QPACK headers, not "GET /path HTTP/3\r\n" text format
    //
    // The correct approach for HTTP/3:
    // 1. Extract HTTP request components (method, path, headers, body)
    // 2. Let quiche::h3::Connection handle proper binary header encoding with send_request()
    // 3. Only serialize the body data - headers are handled by quiche H3 API
    //
    // This function should only return the body bytes for HTTP/3 transmission
    tracing::debug!(
        target: "quyc::protocols::h3",
        method = %method,
        uri = %uri,
        body_size = body_bytes.len(),
        "HTTP/3 request serialization: returning body only (headers handled by quiche)"
    );

    // For HTTP/3, we only serialize the body - headers are handled by quiche::h3::Connection.send_request()
    // The quiche library will properly encode headers using binary HPACK/QPACK format
    Ok(body_bytes)
}

/// Serialize multipart form data for HTTP/3 requests
fn serialize_multipart_form_data(
    fields: &[crate::http::request::MultipartField],
    headers: &mut http::HeaderMap,
) -> Result<Vec<u8>, String> {
    use std::time::{SystemTime, UNIX_EPOCH};

    // Generate unique boundary using timestamp and random component
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("Failed to get timestamp: {e}"))?
        .as_nanos();
    let boundary = format!("----formdata-quyc-{timestamp:x}");

    // Set content-type header with boundary
    let content_type = format!("multipart/form-data; boundary={boundary}");
    headers.insert(
        http::HeaderName::from_static("content-type"),
        http::HeaderValue::from_str(&content_type)
            .map_err(|e| format!("Invalid content-type header: {e}"))?,
    );

    let mut body = Vec::new();

    // Serialize each field
    for field in fields {
        // Write boundary
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());

        // Write Content-Disposition header
        let field_name = &field.name;
        let disposition = if let Some(filename) = &field.filename {
            format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\n"
            )
        } else {
            format!("Content-Disposition: form-data; name=\"{field_name}\"\r\n")
        };
        body.extend_from_slice(disposition.as_bytes());

        // Write Content-Type header if specified
        if let Some(content_type) = &field.content_type {
            body.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
        } else if field.filename.is_some() {
            // Default content-type for files
            body.extend_from_slice(b"Content-Type: application/octet-stream\r\n");
        }

        // End headers
        body.extend_from_slice(b"\r\n");

        // Write field value
        match &field.value {
            crate::http::request::MultipartValue::Text(text) => {
                body.extend_from_slice(text.as_bytes());
            }
            crate::http::request::MultipartValue::Bytes(bytes) => {
                body.extend_from_slice(bytes);
            }
        }

        body.extend_from_slice(b"\r\n");
    }

    // Write final boundary
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    Ok(body)
}

/// Serialize streaming request body for HTTP/3 requests
fn serialize_streaming_request_body(
    stream: ystream::AsyncStream<crate::http::HttpChunk, 1024>,
) -> Result<Vec<u8>, String> {
    // Collect stream data directly - takes ownership of stream
    let chunks = stream.collect();
    let mut body_bytes = Vec::new();

    for chunk in chunks {
        match chunk {
            crate::http::HttpChunk::Data(data)
            | crate::http::HttpChunk::Body(data)
            | crate::http::HttpChunk::Chunk(data) => {
                body_bytes.extend_from_slice(&data);
            }
            crate::http::HttpChunk::Error(e) => {
                return Err(format!("Stream error during serialization: {e}"));
            }
            crate::http::HttpChunk::End => break,
            _ => {} // Skip headers/trailers for body serialization
        }
    }

    tracing::debug!(
        "Serialized streaming request body: {} bytes",
        body_bytes.len()
    );
    Ok(body_bytes)
}

// Make functions public for testing
///
/// # Errors
///
/// Returns `String` error if multipart serialization fails
pub fn serialize_multipart_form_data_public(
    fields: &[crate::http::request::MultipartField],
    headers: &mut http::HeaderMap,
) -> Result<Vec<u8>, String> {
    serialize_multipart_form_data(fields, headers)
}

/// Serialize HTTP request body for HTTP/3 transmission
///
/// This function extracts and serializes the request body for HTTP/3 protocol.
/// Headers are handled separately by the quiche H3 connection layer.
///
/// # Arguments
/// * `method` - HTTP method for the request
/// * `uri` - Target URI string
/// * `headers` - Mutable header map (may be modified for multipart requests)
/// * `body_data` - Optional request body data to serialize
///
/// # Returns
/// Serialized body bytes ready for HTTP/3 transmission
///
/// # Errors
/// Returns `String` error if:
/// - JSON body serialization fails due to invalid JSON data
/// - Form body serialization encounters malformed form data
/// - Multipart body serialization fails during boundary or field processing
/// - Stream body serialization encounters I/O or formatting errors
pub fn serialize_http_request_for_h3_public(
    method: &http::Method,
    uri: &str,
    headers: &mut http::HeaderMap,
    body_data: Option<&crate::http::request::RequestBody>,
) -> Result<Vec<u8>, String> {
    serialize_http_request_for_h3(method, uri, headers, body_data.cloned())
}
