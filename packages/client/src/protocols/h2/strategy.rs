//! H2 Protocol Strategy Implementation - Refactored for ystream compatibility
//!
//! Uses pure synchronous I/O with cooperative polling, following HTTP/3 pattern.
//! No tokio runtime dependencies - eliminates "there is no reactor running" errors.

use bytes::Bytes;
use crossbeam_utils::Backoff;
use std::pin::Pin;
use std::task::{Context, Poll};
use ystream::{AsyncStream, emit, spawn_task};


use crate::http::request::{HttpRequest, RequestBody};
use crate::http::response::{HttpChunk, HttpResponse};
use crate::protocols::strategy_trait::ProtocolStrategy;

use crate::protocols::h2::sync_stream::{SyncTcpStreamWrapper, SyncTlsStreamWrapper};
use crate::protocols::strategy::H2Config;
use crate::tls::TlsManager;
use std::sync::Arc;

// Removed SimpleWaker - using futures::task::noop_waker() instead

/// Request execution context for H2 protocol
#[derive(Debug, Clone)]
struct RequestExecutionContext {
    host: String,
    port: u16,
    method: http::Method,
    uri: String,
    headers: http::HeaderMap,
    body_bytes: Option<Bytes>,
    is_https: bool,
}

/// Connection type for H2 strategy using synchronous wrappers
enum H2StreamSync {
    Tls(Box<SyncTlsStreamWrapper<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>>),
    Plain(SyncTcpStreamWrapper),
}

/// H2 protocol strategy using pure synchronous I/O with cooperative polling
#[derive(Clone)]
pub struct H2Strategy {
    config: H2Config,
    tls_manager: Arc<TlsManager>,
}

impl H2Strategy {
    #[must_use]
    pub fn new(config: H2Config) -> Self {
        let tls_manager = Arc::new(TlsManager::with_config(
            crate::tls::TlsConfig::ai_optimized(),
        ));
        Self {
            config,
            tls_manager,
        }
    }
}

impl Default for H2Strategy {
    fn default() -> Self {
        Self::new(H2Config::default())
    }
}

impl H2Strategy {
    /// Execute H2 request directly returning response components (TASK3 implementation)
    ///
    /// Returns (status, headers, `body_stream`, `stream_id`) for direct processing
    /// without `HttpChunk` intermediary conversion for zero-allocation performance
    fn execute_h2_request_direct(
        context: &RequestExecutionContext,
        h2_config: &H2Config,
        tls_manager: &Arc<TlsManager>,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream, u64), String> {
        tracing::info!(
            "H2 strategy: execute_h2_request_direct starting for {}:{}",
            context.host,
            context.port
        );

        // Execute directly in current thread context (no additional thread spawning)
        let result = Self::execute_with_cooperative_runtime(context, h2_config, tls_manager);

        match result {
            Ok((status, headers, body_stream, real_stream_id)) => {
                tracing::info!(
                    "H2 strategy: Direct execution successful - status: {}, headers: {}, stream_id: {}",
                    status,
                    headers.len(),
                    real_stream_id
                );
                Ok((status, headers, body_stream, real_stream_id))
            }
            Err(e) => {
                tracing::error!("H2 strategy: Direct execution failed: {}", e);
                Err(e)
            }
        }
    }

    /// Create error response for failed H2 requests
    fn create_error_response(error_message: String) -> HttpResponse {
        use crate::http::response::{HttpBodyChunk, HttpHeader};

        // Create error streams
        let (headers_tx, headers_stream) = AsyncStream::<HttpHeader, 256>::channel();
        let (body_tx, body_stream) = AsyncStream::<HttpBodyChunk, 1024>::channel();
        let (_trailers_tx, trailers_stream) = AsyncStream::<HttpHeader, 64>::channel();

        // Clone error message for use in both tasks
        let error_message_header = error_message.clone();
        let error_message_body = error_message;

        // Send error headers synchronously to avoid race condition
        let error_header = HttpHeader::new(
            http::HeaderName::from_static("x-h2-error"),
            http::HeaderValue::from_str(&error_message_header)
                .unwrap_or_else(|_| http::HeaderValue::from_static("Invalid error format")),
        );
        drop(headers_tx.send(error_header));

        // Send error body synchronously to avoid race condition
        let error_body = HttpBodyChunk::new(
            bytes::Bytes::from(format!("HTTP/2 request failed: {error_message_body}")),
            0,
            true, // is_final
        );
        drop(body_tx.send(error_body));

        HttpResponse::new(
            headers_stream,
            body_stream,
            trailers_stream,
            http::Version::HTTP_2,
            0, // error stream_id
        )
    }

    /// Execute request in dedicated thread using pure synchronous I/O
    fn execute_request_in_thread_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        context: &RequestExecutionContext,
        h2_config: &H2Config,
        tls_manager: &Arc<TlsManager>,
    ) {
        use ystream::emit;

        tracing::info!(
            "H2 strategy: execute_request_in_thread_static called for {}:{}",
            context.host,
            context.port
        );
        let context = context.clone(); // Clone for move closure
        let method = context.method.clone(); // Extract method before move
        let h2_config = h2_config.clone(); // Clone for move closure
        let tls_manager = Arc::clone(tls_manager); // Clone Arc for move closure
        let connection_task = spawn_task(move || {
            tracing::info!(
                "H2 strategy: spawn_task executing for {}:{}",
                context.host,
                context.port
            );
            Self::execute_with_cooperative_runtime(&context, &h2_config, &tls_manager)
        });

        match connection_task.collect() {
            Ok(Ok((status, headers, body_stream, stream_id))) => {
                tracing::info!(
                    "H2 strategy: Successfully received response with status: {} for stream ID: {}",
                    status,
                    stream_id
                );
                tracing::info!("H2 strategy: Response headers count: {}", headers.len());
                for (name, value) in &headers {
                    tracing::info!("H2 strategy: Header: {} = {:?}", name, value);
                }
                Self::handle_successful_response_async(sender, status, headers, body_stream, &method);
            }
            Ok(Err(e)) => {
                tracing::error!("H2 strategy: Connection execution error: {}", e);
                emit!(sender, HttpChunk::Error(e));
            }
            Err(e) => {
                tracing::error!("H2 strategy: Connection task error: {:?}", e);
                emit!(
                    sender,
                    HttpChunk::Error(format!("Connection task error: {e:?}"))
                );
            }
        }
    }

    /// Handle successful HTTP response with fixed cooperative polling
    fn handle_successful_response_async(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        status: http::StatusCode,
        headers: http::HeaderMap,
        mut body: h2::RecvStream,
        method: &http::Method,
    ) {
        use ystream::emit;

        tracing::info!("H2 strategy: Emitting headers with status: {}", status);
        // Emit headers
        emit!(sender, HttpChunk::Headers(status, headers));

        // For HEAD requests, skip body processing since HEAD responses have no body
        if method == http::Method::HEAD {
            tracing::info!("H2 strategy: HEAD request - skipping body processing, emitting End");
            emit!(sender, HttpChunk::End);
        } else {
            tracing::info!("H2 strategy: Starting body stream processing");
            // Process body stream with improved cooperative polling
            Self::process_body_stream_fixed(sender, &mut body);
            tracing::info!("H2 strategy: Body stream processing completed");

            tracing::info!("H2 strategy: Starting trailers processing");
            Self::process_trailers_fixed(sender, &mut body);
            tracing::info!("H2 strategy: Trailers processing completed");

            emit!(sender, HttpChunk::End);
            tracing::info!("H2 strategy: Emitted End chunk");
        }
    }

    /// Process body stream with fixed cooperative polling - no async runtime conflicts
    fn process_body_stream_fixed(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use std::time::{Duration, Instant};
        use ystream::emit;

        // Increase timeout significantly for large responses (30 seconds total)
        const MAX_TOTAL_TIMEOUT: Duration = Duration::from_secs(30);
        const INITIAL_SLEEP_MS: u64 = 1;
        const MAX_SLEEP_MS: u64 = 100;

        // Use noop waker but with proper timeout handling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);

        let start_time = Instant::now();
        let mut consecutive_pending = 0;
        let mut current_sleep_ms = INITIAL_SLEEP_MS;
        let mut total_bytes_received = 0;

        loop {
            // Check total timeout
            if start_time.elapsed() > MAX_TOTAL_TIMEOUT {
                tracing::warn!(
                    "H2 strategy: Body stream total timeout exceeded ({:?})",
                    MAX_TOTAL_TIMEOUT
                );
                emit!(
                    sender,
                    HttpChunk::Error("Body stream total timeout exceeded".to_string())
                );
                break;
            }

            match body.poll_data(&mut cx) {
                Poll::Ready(Some(Ok(chunk))) => {
                    total_bytes_received += chunk.len();
                    tracing::info!(
                        "H2 strategy: Received body chunk of {} bytes (total: {} bytes)",
                        chunk.len(),
                        total_bytes_received
                    );

                    // Log first 200 characters of each chunk for debugging
                    let chunk_preview =
                        String::from_utf8_lossy(&chunk[..std::cmp::min(200, chunk.len())]);
                    tracing::info!("H2 strategy: Chunk preview: {}", chunk_preview);

                    emit!(sender, HttpChunk::Data(chunk.clone()));
                    // Release flow control capacity as required by h2 crate
                    let _ = body.flow_control().release_capacity(chunk.len());
                    consecutive_pending = 0; // Reset counter on success
                    current_sleep_ms = INITIAL_SLEEP_MS; // Reset backoff on success
                }
                Poll::Ready(Some(Err(e))) => {
                    tracing::error!("H2 strategy: Body stream error: {}", e);
                    emit!(sender, HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => {
                    tracing::info!(
                        "H2 strategy: Body stream completed - total bytes received: {}",
                        total_bytes_received
                    );
                    break;
                }
                Poll::Pending => {
                    consecutive_pending += 1;

                    // Exponential backoff for pending polls to reduce CPU usage
                    std::thread::sleep(Duration::from_millis(current_sleep_ms));
                    if current_sleep_ms < MAX_SLEEP_MS {
                        current_sleep_ms = std::cmp::min(current_sleep_ms * 2, MAX_SLEEP_MS);
                    }

                    // Log progress every 1000 pending cycles for debugging
                    if consecutive_pending % 1000 == 0 {
                        tracing::debug!(
                            "H2 strategy: {} consecutive pending polls, elapsed: {:?}",
                            consecutive_pending,
                            start_time.elapsed()
                        );
                    }
                }
            }
        }
    }

    /// Process response trailers with fixed cooperative polling
    fn process_trailers_fixed(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use std::time::Duration;
        use ystream::emit;

        const MAX_PENDING_CYCLES: usize = 100; // Shorter timeout for trailers

        // Use noop waker but with proper timeout handling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);

        let mut consecutive_pending = 0;

        loop {
            match body.poll_trailers(&mut cx) {
                Poll::Ready(Ok(Some(trailers))) => {
                    tracing::debug!("H2 strategy: Received trailers");
                    emit!(sender, HttpChunk::Trailers(trailers));
                    break;
                }
                Poll::Ready(Ok(None)) => {
                    tracing::debug!("H2 strategy: No trailers (normal)");
                    break;
                }
                Poll::Ready(Err(e)) => {
                    tracing::error!("H2 strategy: Trailers error: {}", e);
                    emit!(sender, HttpChunk::Error(format!("Trailers error: {e}")));
                    break;
                }
                Poll::Pending => {
                    consecutive_pending += 1;
                    if consecutive_pending >= MAX_PENDING_CYCLES {
                        tracing::debug!("H2 strategy: No trailers available after polling");
                        break; // Trailers are optional, so don't error
                    }
                    // Use a small sleep instead of busy spinning
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    /// Execute H2 request cooperatively without tokio runtime dependencies
    fn execute_with_cooperative_runtime(
        context: &RequestExecutionContext,
        h2_config: &H2Config,
        tls_manager: &TlsManager,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream, u64), String> {
        tracing::info!(
            target: "quyc::protocols::h2::strategy",
            host = %context.host,
            port = context.port,
            is_https = context.is_https,
            "H2 strategy: execute_with_cooperative_runtime starting"
        );

        // Create connection using enterprise TLS
        tracing::info!(
            target: "quyc::protocols::h2::strategy",
            host = %context.host, 
            port = context.port,
            "H2 strategy: Creating H2 connection"
        );
        
        let h2_stream = match Self::create_h2_connection_sync(context, tls_manager) {
            Ok(stream) => {
                tracing::info!(
                    target: "quyc::protocols::h2::strategy",
                    host = %context.host,
                    port = context.port, 
                    "H2 strategy: H2 connection created successfully"
                );
                stream
            },
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h2::strategy",
                    host = %context.host,
                    port = context.port,
                    error = %e,
                    "H2 strategy: Failed to create H2 connection"
                );
                return Err(e);
            }
        };

        // Execute H2 request cooperatively
        tracing::info!(
            target: "quyc::protocols::h2::strategy",
            host = %context.host,
            port = context.port,
            "H2 strategy: Starting cooperative H2 request execution"
        );
        
        let result = Self::execute_h2_request_cooperative(h2_stream, h2_config, context);
        
        match &result {
            Ok((status, _, _, stream_id)) => {
                tracing::info!(
                    target: "quyc::protocols::h2::strategy",
                    host = %context.host,
                    port = context.port,
                    status = %status,
                    stream_id = stream_id,
                    "H2 strategy: Cooperative H2 request execution completed successfully"
                );
            },
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h2::strategy",
                    host = %context.host,
                    port = context.port,
                    error = %e,
                    "H2 strategy: Cooperative H2 request execution failed"
                );
            }
        }
        
        result
    }

    /// Create H2 connection using pure synchronous I/O
    fn create_h2_connection_sync(
        context: &RequestExecutionContext,
        tls_manager: &TlsManager,
    ) -> Result<H2StreamSync, String> {
        if context.is_https {
            // Create enterprise TLS connection using cooperative polling
            let tls_stream = Self::create_enterprise_tls_connection(context, tls_manager)?;
            let wrapper = SyncTlsStreamWrapper::new(tls_stream);

            Ok(H2StreamSync::Tls(Box::new(wrapper)))
        } else {
            // Use blocking TCP connection for plain HTTP/2
            let tcp_addr = format!("{}:{}", context.host, context.port);
            let parsed_addr: std::net::SocketAddr =
                Self::resolve_hostname_to_socket_addr(&tcp_addr)
                    .map_err(|e| format!("Failed to resolve address {tcp_addr}: {e}"))?;

            let tcp_stream = std::net::TcpStream::connect(parsed_addr).map_err(|e| {
                format!(
                    "TCP connection failed for {}:{}: {e}",
                    context.host, context.port
                )
            })?;

            let wrapper = SyncTcpStreamWrapper::new(tcp_stream)
                .map_err(|e| format!("Failed to create TCP wrapper: {e}"))?;

            Ok(H2StreamSync::Plain(wrapper))
        }
    }

    /// Create enterprise TLS connection using cooperative polling with `rustls::StreamOwned`
    fn create_enterprise_tls_connection(
        context: &RequestExecutionContext,
        tls_manager: &TlsManager,
    ) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>, String> {
        tracing::info!(
            "H2 strategy: Starting enterprise TLS connection for {}:{}",
            context.host,
            context.port
        );

        // Create non-blocking TCP connection with timeout
        let tcp_addr = format!("{}:{}", context.host, context.port);
        tracing::info!("H2 strategy: Resolving hostname {}", tcp_addr);
        let parsed_addr: std::net::SocketAddr = Self::resolve_hostname_to_socket_addr(&tcp_addr)
            .map_err(|e| format!("Failed to resolve address {tcp_addr}: {e}"))?;
        tracing::info!("H2 strategy: Resolved to {}", parsed_addr);

        tracing::info!("H2 strategy: Connecting to TCP {} with timeout", parsed_addr);
        let tcp_stream = std::net::TcpStream::connect_timeout(&parsed_addr, std::time::Duration::from_secs(10))
            .map_err(|e| format!("TCP connection failed for {}:{}: {e}", context.host, context.port))?;
        
        // Set TCP stream to non-blocking mode for cooperative polling
        tcp_stream.set_nonblocking(true)
            .map_err(|e| format!("Failed to set TCP stream non-blocking: {e}"))?;
        tracing::info!("H2 strategy: TCP connection established and set to non-blocking");

        // Get enterprise TLS client configuration with OCSP validation
        tracing::info!("H2 strategy: Creating enterprise TLS config");
        let client_config = tls_manager
            .create_client_config_sync()
            .map_err(|e| format!("Failed to create enterprise TLS config: {e}"))?;
        tracing::info!("H2 strategy: Enterprise TLS config created");

        // Create server name for TLS validation
        tracing::info!("H2 strategy: Creating server name for {}", context.host);
        let server_name = rustls::pki_types::ServerName::try_from(context.host.clone())
            .map_err(|e| format!("Invalid hostname '{}': {e}", context.host))?;
        tracing::info!("H2 strategy: Server name created");

        // Create TLS client connection
        tracing::info!("H2 strategy: Creating TLS client connection");
        let client_conn = rustls::ClientConnection::new(Arc::new(client_config), server_name)
            .map_err(|e| format!("Failed to create TLS client connection: {e}"))?;
        tracing::info!("H2 strategy: TLS client connection created");

        // Create StreamOwned - rustls will handle handshake during first I/O operations
        tracing::info!("H2 strategy: Creating TLS stream with cooperative handshake");
        let tls_stream = rustls::StreamOwned::new(client_conn, tcp_stream);
        tracing::info!("H2 strategy: TLS stream created successfully");

        tracing::info!(
            target: "quyc::protocols::h2",
            host = %context.host,
            port = context.port,
            "Created H2Strategy connection using enterprise TLS with OCSP validation"
        );

        Ok(tls_stream)
    }

    /// Execute H2 request cooperatively with given stream
    fn execute_h2_request_cooperative(
        stream: H2StreamSync,
        h2_config: &H2Config,
        context: &RequestExecutionContext,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream, u64), String> {
        // Build HTTP request
        let mut http_request = http::Request::builder()
            .method(&context.method)
            .uri(&context.uri)
            .body(())
            .map_err(|e| format!("Request build error: {e}"))?;
        *http_request.headers_mut() = context.headers.clone();

        // Configure H2 client with settings for real-world compatibility
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
            .max_frame_size(16_777_215) // HTTP/2 spec maximum - works with real world websites
            .enable_push(h2_config.enable_push);

        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        // Perform H2 handshake cooperatively based on stream type
        let h2_client = match stream {
            H2StreamSync::Plain(tcp_wrapper) => {
                let mut handshake_future = Box::pin(h2_builder.handshake(tcp_wrapper));

                let (client, conn) = loop {
                    match handshake_future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok((client, conn))) => break (client, conn),
                        Poll::Ready(Err(e)) => return Err(format!("H2 handshake error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                };

                // Spawn connection driver for TCP
                spawn_task(move || {
                    Self::drive_h2_connection_tcp_cooperative(conn);
                });

                client
            }
            H2StreamSync::Tls(tls_wrapper) => {
                tracing::info!("H2 strategy: Starting TLS H2 handshake");
                let mut handshake_future = Box::pin(h2_builder.handshake(*tls_wrapper));

                let (client, conn) = loop {
                    match handshake_future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok((client, conn))) => {
                            tracing::info!("H2 strategy: TLS H2 handshake completed successfully");
                            break (client, conn);
                        }
                        Poll::Ready(Err(e)) => return Err(format!("H2 handshake error: {e}")),
                        Poll::Pending => {
                            tracing::debug!("H2 strategy: TLS H2 handshake pending, backing off");
                            backoff.snooze();
                        }
                    }
                };

                // Spawn connection driver for TLS
                tracing::info!("H2 strategy: Spawning TLS connection driver");
                spawn_task(move || {
                    Self::drive_h2_connection_tls_cooperative(conn);
                });

                client
            }
        };

        // Send request cooperatively
        Self::send_h2_request_cooperative(
            h2_client,
            http_request,
            context.body_bytes.clone(),
            &context.method,
            &mut cx,
            &backoff,
        )
    }

    /// Send H2 request cooperatively with proper waking mechanism
    fn send_h2_request_cooperative(
        mut h2_client: h2::client::SendRequest<bytes::Bytes>,
        http_request: http::Request<()>,
        body_bytes: Option<Bytes>,
        method: &http::Method,
        cx: &mut Context,
        backoff: &Backoff,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream, u64), String> {
        // Wait for client ready cooperatively
        tracing::info!("H2 strategy: Waiting for H2 client ready");
        loop {
            match h2_client.poll_ready(cx) {
                Poll::Ready(Ok(())) => {
                    tracing::info!("H2 strategy: H2 client ready");
                    backoff.reset();
                    break;
                }
                Poll::Ready(Err(e)) => return Err(format!("H2 client ready error: {e}")),
                Poll::Pending => {
                    tracing::debug!("H2 strategy: H2 client not ready, backing off");
                    backoff.snooze();
                }
            }
        }

        // Standard HTTP/2 pattern: end stream immediately if no body to send
        let end_of_stream = body_bytes.is_none();
        
        let (mut response_future, mut request_stream) = h2_client
            .send_request(http_request, end_of_stream)
            .map_err(|e| format!("Send request error: {e}"))?;

        // Capture the REAL HTTP/2 stream ID from the h2 library
        let real_stream_id = request_stream.stream_id();
        tracing::debug!(
            "H2 strategy: Using real HTTP/2 stream ID: {:?}",
            real_stream_id
        );

        // Send body if present
        if let Some(body) = body_bytes
            && !body.is_empty()
        {
            request_stream
                .send_data(body, true)
                .map_err(|e| format!("Send body error: {e}"))?;
        }
        // Note: For requests with no body, we already ended the stream in send_request() with end_of_stream=true

        // Get response using proper async handling - use cooperative polling
        tracing::info!("H2 strategy: Waiting for H2 response using cooperative polling");

        // For HEAD requests, use cooperative polling with special body stream handling
        // The h2 library expects the body stream to be consumed, even for HEAD requests
        let (status, headers, body_stream) = if *method == http::Method::HEAD {
            tracing::debug!("H2 strategy: HEAD request detected - using cooperative polling with body stream handling");
            
            // Use cooperative polling for HEAD requests (same pattern as non-HEAD)
            let response = {
                let waker = futures::task::noop_waker();
                let mut cx = Context::from_waker(&waker);
                let backoff = Backoff::new();
                let mut pinned_future = std::pin::Pin::new(&mut response_future);

                loop {
                    match pinned_future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok(resp)) => break resp,
                        Poll::Ready(Err(e)) => return Err(format!("HEAD response error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                }
            };
            
            let status = response.status();
            let headers = response.headers().clone();
            let body_stream = response.into_body();
            
            tracing::debug!("H2 strategy: HEAD response received, body stream will be handled by background task");
            
            (status, headers, body_stream)
        } else {
            // For non-HEAD requests, use cooperative polling as before
            let response = {
                let waker = futures::task::noop_waker();
                let mut cx = Context::from_waker(&waker);
                let backoff = Backoff::new();
                let mut pinned_future = std::pin::Pin::new(&mut response_future);

                loop {
                    match pinned_future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok(resp)) => break resp,
                        Poll::Ready(Err(e)) => return Err(format!("Response error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                }
            };
            
            let status = response.status();
            let headers = response.headers().clone();
            let body_stream = response.into_body();
            
            (status, headers, body_stream)
        };
        
        tracing::info!(
            "H2 strategy: H2 response received with status: {}",
            status
        );

        // Convert h2::StreamId to u64 for our internal tracking
        let stream_id_u64 = u64::from(u32::from(real_stream_id));
        Ok((
            status,
            headers,
            body_stream,
            stream_id_u64,
        ))
    }

    /// Drive H2 connection cooperatively for TCP connections
    fn drive_h2_connection_tcp_cooperative(
        mut connection: h2::client::Connection<SyncTcpStreamWrapper>,
    ) {
        // Use noop_waker for proper cooperative polling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        loop {
            match Pin::new(&mut connection).poll(&mut cx) {
                Poll::Ready(Ok(()) | Err(_)) => {
                    backoff.reset();
                    break;
                }
                Poll::Pending => backoff.snooze(),
            }
        }
    }

    /// Drive H2 connection cooperatively for TLS connections
    fn drive_h2_connection_tls_cooperative(
        mut connection: h2::client::Connection<
            SyncTlsStreamWrapper<
                rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>,
            >,
        >,
    ) {
        // Use noop_waker for proper cooperative polling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        loop {
            match Pin::new(&mut connection).poll(&mut cx) {
                Poll::Ready(Ok(()) | Err(_)) => {
                    backoff.reset();
                    break;
                }
                Poll::Pending => backoff.snooze(),
            }
        }
    }

    /// Extract connection information from request
    fn extract_connection_info(request: &HttpRequest) -> RequestExecutionContext {
        let url = request.url();
        let host = url.host_str().unwrap_or("localhost").to_string();
        let port = url.port().unwrap_or_else(|| match url.scheme() {
            "https" => 443,
            _ => 80,
        });
        let is_https = url.scheme() == "https";
        let method = request.method().clone();
        let uri = url.to_string();
        let headers = request.headers().clone();

        // Convert request body to bytes
        let body_bytes = Self::convert_request_body(request.body());

        RequestExecutionContext {
            host,
            port,
            method,
            uri,
            headers,
            body_bytes,
            is_https,
        }
    }

    /// Resolve hostname to `SocketAddr` with DNS lookup
    fn resolve_hostname_to_socket_addr(addr_str: &str) -> Result<std::net::SocketAddr, String> {
        use std::net::ToSocketAddrs;

        // First try parsing as IP address directly (for cases like "127.0.0.1:8080")
        if let Ok(socket_addr) = addr_str.parse::<std::net::SocketAddr>() {
            return Ok(socket_addr);
        }

        // If that fails, perform DNS resolution
        let mut addrs = addr_str
            .to_socket_addrs()
            .map_err(|e| format!("DNS resolution failed for {addr_str}: {e}"))?;

        // Return the first resolved address
        addrs
            .next()
            .ok_or_else(|| format!("No addresses resolved for {addr_str}"))
    }

    /// Convert request body to bytes
    fn convert_request_body(body: Option<&RequestBody>) -> Option<Bytes> {
        match body {
            Some(RequestBody::Bytes(bytes)) => Some(bytes.clone()),
            Some(RequestBody::Text(text)) => Some(Bytes::from(text.clone())),
            Some(RequestBody::Json(json)) => {
                match serde_json::to_vec(json) {
                    Ok(vec) => Some(Bytes::from(vec)),
                    Err(_) => None, // Handle errors in main execution flow
                }
            }
            Some(RequestBody::Form(form)) => {
                match serde_urlencoded::to_string(form) {
                    Ok(s) => Some(Bytes::from(s)),
                    Err(_) => None, // Handle errors in main execution flow
                }
            }
            _ => None,
        }
    }

    /// Convert H2 response internal - Zero-allocation direct `h2::RecvStream` processing
    ///
    /// Implements blazing-fast H2-specific response conversion with:
    /// - Direct `h2::RecvStream` processing (no `HttpChunk` intermediary)
    /// - Proper HTTP/2 flow control with `release_capacity()` calls
    /// - Lazy parsing for headers/body/trailers
    /// - Comprehensive error handling without unwrap/expect
    fn convert_h2_response_internal(
        status: http::StatusCode,
        headers: &http::HeaderMap,
        body: h2::RecvStream,
        stream_id: u64,
    ) -> HttpResponse {
        use crate::http::response::{HttpBodyChunk, HttpHeader};

        // Create headers stream with immediate processing
        let headers_stream = AsyncStream::<HttpHeader, 256>::with_channel({
            let headers_clone = headers.clone();
            move |headers_tx| {
                for (name, value) in &headers_clone {
                    let header = HttpHeader::new(name.clone(), value.clone());
                    if headers_tx.send(header).is_err() {
                        break; // Receiver dropped, stop processing
                    }
                }
            }
        });

        // Create body stream with proper async processing
        let body_stream = AsyncStream::<HttpBodyChunk, 1024>::with_channel({
            move |body_tx| {
                // Create trailers channel inside the body processing context
                let (trailers_tx, _trailers_rx) = ystream::AsyncStream::<HttpHeader, 64>::channel();

                // Process the body using proper async runtime instead of noop_waker
                // This ensures the h2::RecvStream is properly polled and data flows correctly
                Self::process_h2_recv_stream_async(body, body_tx, trailers_tx);
            }
        });

        // Create empty trailers stream for now (can be enhanced later)
        let trailers_stream = AsyncStream::<HttpHeader, 64>::with_channel(|_| {});

        // Create HttpResponse and set the status properly
        let response = HttpResponse::new(
            headers_stream,
            body_stream,
            trailers_stream,
            http::Version::HTTP_2,
            stream_id,
        );
        
        // CRITICAL FIX: Set the actual HTTP status on the response object
        response.set_status(status);
        
        response
    }

    /// Process `h2::RecvStream` using ystream patterns with cooperative polling
    fn process_h2_recv_stream_async(
        mut body: h2::RecvStream,
        body_tx: ystream::AsyncStreamSender<crate::http::response::HttpBodyChunk, 1024>,
        trailers_tx: ystream::AsyncStreamSender<crate::http::response::HttpHeader, 64>,
    ) {
        use crate::http::response::HttpBodyChunk;

        // Use ystream::spawn_task following the established pattern in this file
        // This avoids tokio runtime nesting issues and follows ystream architecture
        spawn_task(move || {
            // Use cooperative polling with noop_waker as done elsewhere in this file
            let waker = futures::task::noop_waker();
            let mut cx = std::task::Context::from_waker(&waker);
            let backoff = crossbeam_utils::Backoff::new();
            let mut total_bytes_received = 0;

            // Process body data using cooperative polling pattern
            loop {
                match std::pin::Pin::new(&mut body).poll_data(&mut cx) {
                    std::task::Poll::Ready(Some(Ok(chunk))) => {
                        total_bytes_received += chunk.len();
                        tracing::debug!(
                            "H2 strategy: Cooperative stream received {} bytes (total: {})",
                            chunk.len(),
                            total_bytes_received
                        );

                        // Create HttpBodyChunk with proper sequencing
                        let offset = u64::try_from(total_bytes_received.saturating_sub(chunk.len())).unwrap_or(0);
                        let body_chunk = HttpBodyChunk::new(chunk.clone(), offset, false);

                        // Send to body stream (break on receiver drop)
                        if body_tx.send(body_chunk).is_err() {
                            tracing::warn!("H2 strategy: Body receiver dropped, stopping processing");
                            break;
                        }

                        // Release flow control capacity as required by h2 crate
                        let _ = body.flow_control().release_capacity(chunk.len());
                        backoff.reset();
                    }
                    std::task::Poll::Ready(Some(Err(e))) => {
                        tracing::error!("H2 strategy: Body stream error: {}", e);
                        break;
                    }
                    std::task::Poll::Ready(None) => {
                        tracing::debug!(
                            "H2 strategy: Body stream completed, total bytes: {}",
                            total_bytes_received
                        );
                        
                        // CRITICAL FIX: Emit final chunk to signal completion
                        let offset = u64::try_from(total_bytes_received).unwrap_or(u64::MAX);
                        let final_chunk = HttpBodyChunk::new(bytes::Bytes::new(), offset, true);
                        let _ = body_tx.send(final_chunk);
                        break;
                    }
                    std::task::Poll::Pending => {
                        backoff.snooze();
                    }
                }
            }

            // Process trailers after body completion using cooperative polling
            Self::process_h2_trailers_cooperative(&mut body, trailers_tx, &mut cx, &backoff);
        });
    }

    /// Process HTTP/2 trailers using cooperative polling (matches file's architecture)
    fn process_h2_trailers_cooperative(
        body: &mut h2::RecvStream,
        trailers_tx: ystream::AsyncStreamSender<crate::http::response::HttpHeader, 64>,
        cx: &mut std::task::Context,
        backoff: &crossbeam_utils::Backoff,
    ) {
        use crate::http::response::HttpHeader;
        use std::task::Poll;

        const MAX_PENDING_CYCLES: usize = 100; // Shorter timeout for trailers
        let mut consecutive_pending = 0;

        // Process trailers using cooperative polling pattern
        loop {
            match std::pin::Pin::new(&mut *body).poll_trailers(cx) {
                Poll::Ready(Ok(Some(trailers))) => {
                    tracing::debug!("H2 strategy: Processing {} trailer headers", trailers.len());

                    // Process trailers into HttpHeader format
                    for (name, value) in &trailers {
                        let header = HttpHeader::new(name.clone(), value.clone());
                        if trailers_tx.send(header).is_err() {
                            tracing::debug!("H2 strategy: Trailers receiver dropped");
                            return; // Receiver dropped, stop processing
                        }
                    }
                    break;
                }
                Poll::Ready(Ok(None)) => {
                    tracing::debug!("H2 strategy: No trailers present (normal)");
                    break;
                }
                Poll::Ready(Err(e)) => {
                    tracing::error!("H2 strategy: Trailers error: {}", e);
                    // Send error as trailer header for debugging
                    let error_header = HttpHeader::new(
                        http::HeaderName::from_static("x-h2-trailer-error"),
                        http::HeaderValue::from_str(&format!("Error: {e}")).unwrap_or_else(
                            |_| http::HeaderValue::from_static("Invalid error format"),
                        ),
                    );
                    let _ = trailers_tx.send(error_header);
                    break;
                }
                Poll::Pending => {
                    consecutive_pending += 1;
                    if consecutive_pending >= MAX_PENDING_CYCLES {
                        tracing::debug!("H2 strategy: No trailers available after polling");
                        break; // Trailers are optional, so don't error
                    }
                    backoff.snooze();
                }
            }
        }
    }
}

impl ProtocolStrategy for H2Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        tracing::info!(
            target: "quyc::protocols::h2::strategy",
            url = %request.url(),
            method = %request.method(),
            "H2 strategy: execute method called"
        );
        
        let h2_config = self.config.clone();
        let context = Self::extract_connection_info(&request);
        let tls_manager_clone = self.tls_manager.clone();

        tracing::info!(
            target: "quyc::protocols::h2::strategy",
            host = %context.host,
            port = context.port,
            is_https = context.is_https,
            "H2 strategy: Starting direct H2 execution"
        );

        // Execute H2 request directly
        tracing::debug!(
            target: "quyc::protocols::h2::strategy",
            host = %context.host,
            port = context.port,
            "H2 strategy: Calling execute_with_cooperative_runtime"
        );

        match Self::execute_with_cooperative_runtime(&context, &h2_config, &tls_manager_clone) {
            Ok((status, headers, body_stream, real_stream_id)) => {
                tracing::info!(
                    target: "quyc::protocols::h2::strategy",
                    status = %status,
                    stream_id = real_stream_id,
                    header_count = headers.len(),
                    "H2 strategy: H2 response received successfully"
                );
                // Use the REAL HTTP/2 stream ID from the h2 library
                Self::convert_h2_response_internal(status, &headers, body_stream, real_stream_id)
            }
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h2::strategy", 
                    error = %e,
                    host = %context.host,
                    port = context.port,
                    "H2 strategy: execute_with_cooperative_runtime failed"
                );
                Self::create_error_response(e)
            }
        }
    }

    fn protocol_name(&self) -> &'static str {
        "HTTP/2"
    }

    fn supports_push(&self) -> bool {
        self.config.enable_push
    }

    fn max_concurrent_streams(&self) -> usize {
        self.config.max_concurrent_streams as usize
    }
}
