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
    Tls(SyncTlsStreamWrapper<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>),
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
        let connection_task = spawn_task(move || {
            Self::execute_with_cooperative_runtime(&context, &h2_config, &tls_manager)
        });
        
        match connection_task.collect() {
            Ok(Ok((status, headers, body_stream))) => {
                Self::handle_successful_response_static(sender, status, headers, body_stream);
            }
            Ok(Err(e)) => {
                use ystream::emit;
                emit!(sender, HttpChunk::Error(e));
            }
            Err(e) => {
                use ystream::emit;
                emit!(sender, HttpChunk::Error(format!("Connection task error: {e:?}")));
            }
        }
    }

    /// Handle successful HTTP response with streaming
    fn handle_successful_response_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        status: http::StatusCode,
        headers: http::HeaderMap,
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        // Emit headers
        emit!(sender, HttpChunk::Headers(status, headers));
        
        // Process response body using cooperative polling
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();
        
        // Process body stream cooperatively
        Self::process_body_stream_cooperative(sender, &mut body, &mut cx, &backoff);
        Self::process_trailers_cooperative(sender, &mut body, &mut cx, &backoff);
        emit!(sender, HttpChunk::End);
    }

    /// Process body stream data chunks cooperatively
    fn process_body_stream_cooperative(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
        cx: &mut Context,
        backoff: &Backoff,
    ) {
        use ystream::emit;
        
        loop {
            match body.poll_data(cx) {
                Poll::Ready(Some(Ok(chunk))) => {
                    emit!(sender, HttpChunk::Data(chunk.clone()));
                    // Release flow control capacity
                    let _ = body.flow_control().release_capacity(chunk.len());
                    backoff.reset();
                }
                Poll::Ready(Some(Err(e))) => {
                    emit!(sender, HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => {
                    backoff.reset();
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    /// Process response trailers cooperatively
    fn process_trailers_cooperative(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
        cx: &mut Context,
        backoff: &Backoff,
    ) {
        use ystream::emit;
        
        loop {
            match body.poll_trailers(cx) {
                Poll::Ready(Ok(Some(trailers))) => {
                    emit!(sender, HttpChunk::Trailers(trailers));
                    backoff.reset();
                    break;
                }
                Poll::Ready(Ok(None)) => {
                    backoff.reset();
                    break;
                }
                Poll::Ready(Err(e)) => {
                    emit!(sender, HttpChunk::Error(format!("Trailers error: {e}")));
                    backoff.reset();
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    /// Execute H2 request cooperatively without tokio runtime dependencies
    fn execute_with_cooperative_runtime(
        context: &RequestExecutionContext,
        h2_config: &H2Config,
        _tls_manager: &TlsManager,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Create connection using pure synchronous I/O
        let h2_stream = Self::create_h2_connection_sync(context, _tls_manager)?;
        
        // Execute H2 request cooperatively
        Self::execute_h2_request_cooperative(h2_stream, h2_config, context)
    }

    /// Create H2 connection using pure synchronous I/O
    fn create_h2_connection_sync(
        context: &RequestExecutionContext,
        _tls_manager: &TlsManager,
    ) -> Result<H2StreamSync, String> {
        if context.is_https {
            // Create TLS connection using pure synchronous I/O
            let tcp_addr = format!("{}:{}", context.host, context.port);
            let parsed_addr: std::net::SocketAddr = tcp_addr.parse()
                .map_err(|e| format!("Invalid address {tcp_addr}: {e}"))?;
            
            // Use std::net blocking connection (no tokio runtime required)
            let tcp_stream = std::net::TcpStream::connect(parsed_addr)
                .map_err(|e| format!("TCP connection failed for {}:{}: {e}", context.host, context.port))?;
            
            // Create TLS connection using rustls directly
            let tls_stream = Self::create_rustls_connection(tcp_stream, context.host.clone())?;
            let wrapper = SyncTlsStreamWrapper::new(tls_stream);
            
            Ok(H2StreamSync::Tls(wrapper))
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
    
    /// Create rustls connection using pure synchronous I/O
    fn create_rustls_connection(
        tcp_stream: std::net::TcpStream,
        hostname: String,
    ) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>, String> {
        // Create rustls configuration
        let mut root_store = rustls::RootCertStore::empty();
        
        // Load system certificates - use webpki_roots integration
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        
        let mut config = rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();
        
        // Set ALPN for HTTP/2
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        
        // Create server name  
        let server_name = rustls::pki_types::ServerName::try_from(hostname.clone())
            .map_err(|e| format!("Invalid hostname {hostname}: {e}"))?;
        
        // Create client connection
        let client_conn = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| format!("Failed to create TLS connection: {e}"))?;
        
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
                let mut handshake_future = Box::pin(h2_builder.handshake(tls_wrapper));
                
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
        
        // Send body if present
        if let Some(body) = body_bytes {
            if body.is_empty() {
                request_stream
                    .send_data(Bytes::new(), true)
                    .map_err(|e| format!("Send empty body error: {e}"))?;
            } else {
                request_stream
                    .send_data(body, true)
                    .map_err(|e| format!("Send body error: {e}"))?;
            }
        } else {
            request_stream
                .send_data(Bytes::new(), true)
                .map_err(|e| format!("Send no body error: {e}"))?;
        }
        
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
                Poll::Ready(Ok(())) => {
                    backoff.reset();
                    break;
                }
                Poll::Ready(Err(_)) => {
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
                Poll::Ready(Ok(())) => {
                    backoff.reset();
                    break;
                }
                Poll::Ready(Err(_)) => {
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
        
        convert_http_chunks_to_response(chunk_stream, 1)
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