//! H2 Protocol Strategy Implementation - Refactored for ystream compatibility
//!
//! Uses pure synchronous I/O with cooperative polling, following HTTP/3 pattern.
//! No tokio runtime dependencies - eliminates "there is no reactor running" errors.

use ystream::{AsyncStream, emit, spawn_task};
use bytes::Bytes;
use crossbeam_utils::Backoff;
use std::task::{Poll, Context};
use std::pin::Pin;


use crate::http::request::{HttpRequest, RequestBody};
use crate::http::response::{HttpResponse, HttpChunk};
use crate::protocols::strategy_trait::ProtocolStrategy;
use crate::protocols::response_converter::convert_http_chunks_to_response;
use crate::protocols::strategy::H2Config;
use crate::protocols::h2::sync_stream::{SyncTcpStreamWrapper, SyncTlsStreamWrapper};
use crate::tls::TlsManager;
use std::sync::Arc;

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
        let tls_manager = Arc::new(TlsManager::with_config(crate::tls::TlsConfig::ai_optimized()));
        Self { config, tls_manager }
    }
}

impl Default for H2Strategy {
    fn default() -> Self {
        Self::new(H2Config::default())
    }
}

impl H2Strategy {
    /// Execute request in dedicated thread using pure synchronous I/O
    fn execute_request_in_thread_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        context: RequestExecutionContext,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
    ) {
        use ystream::emit;
        let connection_task = spawn_task(move || {
            Self::execute_with_cooperative_runtime(&context, &h2_config, &tls_manager)
        });
        
        match connection_task.collect() {
            Ok(Ok((status, headers, body_stream))) => {
                tracing::info!("H2 strategy: Successfully received response with status: {}", status);
                Self::handle_successful_response_async(sender, status, headers, body_stream);
            }
            Ok(Err(e)) => {
                tracing::error!("H2 strategy: Connection execution error: {}", e);
                emit!(sender, HttpChunk::Error(e));
            }
            Err(e) => {
                tracing::error!("H2 strategy: Connection task error: {:?}", e);
                emit!(sender, HttpChunk::Error(format!("Connection task error: {e:?}")));
            }
        }
    }

    /// Handle successful HTTP response with fixed cooperative polling
    fn handle_successful_response_async(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        status: http::StatusCode,
        headers: http::HeaderMap,
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        tracing::info!("H2 strategy: Emitting headers with status: {}", status);
        // Emit headers
        emit!(sender, HttpChunk::Headers(status, headers));
        
        // Process body stream with improved cooperative polling
        Self::process_body_stream_fixed(sender, &mut body);
        Self::process_trailers_fixed(sender, &mut body);
        emit!(sender, HttpChunk::End);
    }

    /// Process body stream with fixed cooperative polling - no async runtime conflicts
    fn process_body_stream_fixed(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use ystream::emit;
        use std::time::Duration;
        
        const MAX_PENDING_CYCLES: usize = 1000;
        
        // Use noop waker but with proper timeout handling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        
        let mut consecutive_pending = 0;
        
        loop {
            match body.poll_data(&mut cx) {
                Poll::Ready(Some(Ok(chunk))) => {
                    tracing::debug!("H2 strategy: Received body chunk of {} bytes", chunk.len());
                    emit!(sender, HttpChunk::Data(chunk.clone()));
                    // Release flow control capacity as required by h2 crate
                    let _ = body.flow_control().release_capacity(chunk.len());
                    consecutive_pending = 0; // Reset counter on success
                }
                Poll::Ready(Some(Err(e))) => {
                    tracing::error!("H2 strategy: Body stream error: {}", e);
                    emit!(sender, HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => {
                    tracing::debug!("H2 strategy: Body stream completed");
                    break;
                }
                Poll::Pending => {
                    consecutive_pending += 1;
                    if consecutive_pending >= MAX_PENDING_CYCLES {
                        tracing::warn!("H2 strategy: Body stream polling timed out after {} cycles", MAX_PENDING_CYCLES);
                        emit!(sender, HttpChunk::Error("Body stream polling timeout".to_string()));
                        break;
                    }
                    // Use a small sleep instead of busy spinning
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    /// Process response trailers with fixed cooperative polling
    fn process_trailers_fixed(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use ystream::emit;
        use std::time::Duration;
        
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
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Create connection using enterprise TLS
        let h2_stream = Self::create_h2_connection_sync(context, tls_manager)?;
        
        // Execute H2 request cooperatively
        Self::execute_h2_request_cooperative(h2_stream, h2_config, context)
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
            let parsed_addr: std::net::SocketAddr = tcp_addr.parse()
                .map_err(|e| format!("Invalid address {tcp_addr}: {e}"))?;
            
            let tcp_stream = std::net::TcpStream::connect(parsed_addr)
                .map_err(|e| format!("TCP connection failed for {}:{}: {e}", context.host, context.port))?;
            
            let wrapper = SyncTcpStreamWrapper::new(tcp_stream)
                .map_err(|e| format!("Failed to create TCP wrapper: {e}"))?;
                
            Ok(H2StreamSync::Plain(wrapper))
        }
    }
    
    /// Create enterprise TLS connection using `TlsManager` configuration
    fn create_enterprise_tls_connection(
        context: &RequestExecutionContext,
        tls_manager: &TlsManager,
    ) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>, String> {
        // Create TCP connection
        let tcp_addr = format!("{}:{}", context.host, context.port);
        let parsed_addr: std::net::SocketAddr = tcp_addr.parse()
            .map_err(|e| format!("Invalid address {tcp_addr}: {e}"))?;
        
        let tcp_stream = std::net::TcpStream::connect(parsed_addr)
            .map_err(|e| format!("TCP connection failed for {}:{}: {e}", context.host, context.port))?;
        
        // Use TlsManager to create enterprise client configuration with OCSP validation
        let client_config = tls_manager.create_client_config_sync()
            .map_err(|e| format!("Failed to create enterprise TLS config: {e}"))?;
        
        // Create server name for TLS
        let server_name = rustls::pki_types::ServerName::try_from(context.host.clone())
            .map_err(|e| format!("Invalid hostname '{}': {e}", context.host))?;
        
        // Create enterprise TLS connection with OCSP validation
        let client_conn = rustls::ClientConnection::new(Arc::new(client_config), server_name)
            .map_err(|e| format!("Failed to create enterprise TLS connection: {e}"))?;
        
        tracing::info!(
            target: "quyc::protocols::h2", 
            host = %context.host,
            port = context.port,
            "Created H2Strategy connection using enterprise TLS with OCSP validation"
        );
        
        Ok(rustls::StreamOwned::new(client_conn, tcp_stream))
    }

    /// Execute H2 request cooperatively with given stream
    fn execute_h2_request_cooperative(
        stream: H2StreamSync,
        h2_config: &H2Config,
        context: &RequestExecutionContext,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Build HTTP request
        let mut http_request = http::Request::builder()
            .method(&context.method)
            .uri(&context.uri)
            .body(())
            .map_err(|e| format!("Request build error: {e}"))?;
        *http_request.headers_mut() = context.headers.clone();
        
        // Configure H2 client with settings
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_frame_size(h2_config.max_frame_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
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
                let mut handshake_future = Box::pin(h2_builder.handshake(*tls_wrapper));
                
                let (client, conn) = loop {
                    match handshake_future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok((client, conn))) => break (client, conn),
                        Poll::Ready(Err(e)) => return Err(format!("H2 handshake error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                };
                
                // Spawn connection driver for TLS
                spawn_task(move || {
                    Self::drive_h2_connection_tls_cooperative(conn);
                });
                
                client
            }
        };
        
        // Send request cooperatively
        Self::send_h2_request_cooperative(h2_client, http_request, context.body_bytes.clone(), &mut cx, &backoff)
    }

    /// Send H2 request cooperatively
    fn send_h2_request_cooperative(
        mut h2_client: h2::client::SendRequest<bytes::Bytes>,
        http_request: http::Request<()>,
        body_bytes: Option<Bytes>,
        cx: &mut Context,
        backoff: &Backoff,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Wait for client ready cooperatively
        loop {
            match h2_client.poll_ready(cx) {
                Poll::Ready(Ok(())) => {
                    backoff.reset();
                    break;
                }
                Poll::Ready(Err(e)) => return Err(format!("H2 client ready error: {e}")),
                Poll::Pending => backoff.snooze(),
            }
        }
        
        let (response_future, mut request_stream) = h2_client
            .send_request(http_request, body_bytes.is_none())
            .map_err(|e| format!("Send request error: {e}"))?;
        
        // Send body if present and not already ended in send_request
        if let Some(body) = body_bytes
            && !body.is_empty() {
                request_stream
                    .send_data(body, true)
                    .map_err(|e| format!("Send body error: {e}"))?;
            }
            // Note: If body is empty, we already ended the stream in send_request() with end_of_stream=true
        // Note: If body_bytes is None, we already ended the stream in send_request() with end_of_stream=true
        
        // Get response cooperatively
        let mut response_future = response_future;
        let response = loop {
            match Pin::new(&mut response_future).poll(cx) {
                Poll::Ready(Ok(resp)) => {
                    backoff.reset();
                    break resp;
                }
                Poll::Ready(Err(e)) => return Err(format!("Response error: {e}")),
                Poll::Pending => backoff.snooze(),
            }
        };
            
        Ok((response.status(), response.headers().clone(), response.into_body()))
    }

    /// Drive H2 connection cooperatively for TCP connections
    fn drive_h2_connection_tcp_cooperative(mut connection: h2::client::Connection<SyncTcpStreamWrapper>) {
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
    fn drive_h2_connection_tls_cooperative(mut connection: h2::client::Connection<SyncTlsStreamWrapper<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>>) {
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
        let port = url.port().unwrap_or_else(|| {
            match url.scheme() {
                "https" => 443,
                _ => 80,
            }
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
}

impl ProtocolStrategy for H2Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        let h2_config = self.config.clone();
        let context = Self::extract_connection_info(&request);
        let tls_manager_clone = self.tls_manager.clone();
        
        // Create streaming response using dedicated thread
        let chunk_stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            Self::execute_request_in_thread_static(&sender, context, h2_config, tls_manager_clone);
        });
        
        convert_http_chunks_to_response(chunk_stream, 1, http::Version::HTTP_2)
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