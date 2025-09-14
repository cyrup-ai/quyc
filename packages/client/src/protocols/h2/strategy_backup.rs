//! H2 Protocol Strategy Implementation
//!
//! Uses existing `H2Connection` infrastructure with thread-spawned streaming patterns.
//! Follows async-stream architecture: `std::thread::spawn` + emit! (NO async/await).

use ystream::{AsyncStream, emit, spawn_task};
use bytes::Bytes;
use tokio::net::TcpStream;
use crossbeam_utils::Backoff;
use std::task::{Poll, Context};
use std::pin::Pin;
use std::future::Future;

use crate::http::request::{HttpRequest, RequestBody};
use crate::http::response::{HttpResponse, HttpChunk};
use crate::protocols::strategy_trait::ProtocolStrategy;
use crate::protocols::response_converter::convert_http_chunks_to_response;
use crate::protocols::strategy::H2Config;
use crate::tls::TlsManager;
use std::sync::Arc;

/// Request execution context for H2 protocol
///
/// Groups request parameters to reduce function parameter count
/// for internal `execute_with_runtime` function.
#[derive(Debug, Clone)]
struct RequestExecutionContext<'a> {
    url: &'a url::Url,
    host: &'a str,
    port: u16,
    method: &'a http::Method,
    uri: &'a str,
    headers: http::HeaderMap,
    body_bytes: Option<Bytes>,
}

/// Thread request parameters for `execute_request_in_thread_static`
///
/// Groups HTTP request parameters to reduce function parameter count
/// and improve maintainability.
#[derive(Debug)]
struct ThreadRequestParams {
    method: http::Method,
    uri: String,
    headers: http::HeaderMap,
    body_bytes: Option<Bytes>,
}

/// Connection information extracted from request
#[derive(Debug, Clone)]
struct ConnectionInfo {
    url: url::Url,
    host: String,
    port: u16,
}

/// Connection type for H2 strategy
enum H2Stream {
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    Plain(TcpStream),
}

/// H2 protocol strategy using `H2Connection` infrastructure
#[derive(Clone)]
pub struct H2Strategy {
    config: H2Config,
    tls_manager: Arc<TlsManager>, // Reusable TLS manager for connection pooling
    runtime_handle: Option<tokio::runtime::Handle>, // Optional tokio runtime handle for std::thread contexts
}

impl H2Strategy {
    #[must_use] 
    pub fn new(config: H2Config) -> Self {
        let tls_manager = Arc::new(TlsManager::with_config(crate::tls::TlsConfig::ai_optimized()));
        let runtime_handle = tokio::runtime::Handle::try_current().ok();
        Self { config, tls_manager, runtime_handle }
    }
}

impl Default for H2Strategy {
    fn default() -> Self {
        Self::new(H2Config::default())
    }
}

impl H2Strategy {

    /// Send H2 request using client (generic over connection type)
    async fn send_h2_request(
        h2_client: h2::client::SendRequest<bytes::Bytes>,
        http_request: http::Request<()>,
        body_bytes: Option<Bytes>,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Wait for client ready and send request
        let mut ready_client = h2_client
            .ready()
            .await
            .map_err(|e| format!("H2 client ready error: {e}"))?;
        
        let (response, mut request_stream) = ready_client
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
        
        // Get response
        let response = response
            .await
            .map_err(|e| format!("Response error: {e}"))?;
            
        Ok((response.status(), response.headers().clone(), response.into_body()))
    }

    /// Execute H2 request with given stream
    async fn execute_h2_request(
        stream: H2Stream,
        h2_config: &H2Config,
        method: &http::Method,
        uri: &str,
        headers: http::HeaderMap,
        body_bytes: Option<Bytes>,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Build HTTP request
        let mut http_request = http::Request::builder()
            .method(method)
            .uri(uri)
            .body(())
            .map_err(|e| format!("Request build error: {e}"))?;
        *http_request.headers_mut() = headers;
        
        // Configure H2 client with settings
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_frame_size(h2_config.max_frame_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
            .enable_push(h2_config.enable_push);
        
        // Perform H2 handshake based on stream type - handle each type separately
        match stream {
            H2Stream::Tls(tls_stream) => {
                let (h2_client, connection) = h2_builder
                    .handshake(*tls_stream)
                    .await
                    .map_err(|e| format!("H2 handshake error: {e}"))?;
                
                // Spawn connection driver
                tokio::spawn(async move {
                    let _ = connection.await;
                });
                
                Self::send_h2_request(h2_client, http_request, body_bytes).await
            }
            H2Stream::Plain(tcp_stream) => {
                let (h2_client, connection) = h2_builder
                    .handshake(tcp_stream)
                    .await
                    .map_err(|e| format!("H2 handshake error: {e}"))?;
                
                // Spawn connection driver
                tokio::spawn(async move {
                    let _ = connection.await;
                });
                
                Self::send_h2_request(h2_client, http_request, body_bytes).await
            }
        }
    }

    /// Extract connection information from request
    fn extract_connection_info(request: &HttpRequest) -> ConnectionInfo {
        let url = request.url().clone();
        let host = url.host_str().unwrap_or("localhost").to_string();
        let port = url.port().unwrap_or_else(|| {
            match url.scheme() {
                "https" => 443,
                _ => 80,
            }
        });
        ConnectionInfo { url, host, port }
    }

    /// Convert `HttpRequest` components to appropriate format
    fn convert_request_components(request: &HttpRequest) -> Result<(http::Method, String, http::HeaderMap, Option<Bytes>), crate::http::response::types::BoxedHttpResponse> {
        let method = request.method().clone();
        let uri = request.url().to_string();
        let headers = request.headers().clone();
        let body_bytes = Self::convert_request_body(request.body())?;
        Ok((method, uri, headers, body_bytes))
    }

    /// Convert request body to bytes
    fn convert_request_body(body: Option<&RequestBody>) -> Result<Option<Bytes>, crate::http::response::types::BoxedHttpResponse> {
        match body {
            Some(RequestBody::Bytes(bytes)) => Ok(Some(bytes.clone())),
            Some(RequestBody::Text(text)) => Ok(Some(Bytes::from(text.clone()))),
            Some(RequestBody::Json(json)) => {
                match serde_json::to_vec(json) {
                    Ok(vec) => Ok(Some(Bytes::from(vec))),
                    Err(e) => {
                        let error_stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
                            use ystream::emit;
                            emit!(sender, HttpChunk::Error(format!("JSON serialization error: {e}")));
                        });
                        Err(Box::new(convert_http_chunks_to_response(error_stream, 1)))
                    }
                }
            }
            Some(RequestBody::Form(form)) => {
                match serde_urlencoded::to_string(form) {
                    Ok(s) => Ok(Some(Bytes::from(s))),
                    Err(e) => {
                        let error_stream = AsyncStream::with_channel(move |sender| {
                            use ystream::emit;
                            emit!(sender, HttpChunk::Error(format!("Form serialization error: {e}")));
                        });
                        Err(Box::new(convert_http_chunks_to_response(error_stream, 1)))
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// Execute request in dedicated thread
    fn execute_request_in_thread_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        connection_info: ConnectionInfo,
        request_params: ThreadRequestParams,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
        runtime_handle: Option<tokio::runtime::Handle>,
    ) {
        use ystream::spawn_task;
        
        let connection_and_request_task = spawn_task(move || {
            // Establish tokio runtime context in the spawned thread if available
            let _guard = runtime_handle.as_ref().map(|handle| handle.enter());
            let context = RequestExecutionContext {
                url: &connection_info.url,
                host: &connection_info.host,
                port: connection_info.port,
                method: &request_params.method,
                uri: &request_params.uri,
                headers: request_params.headers,
                body_bytes: request_params.body_bytes,
            };
            Self::execute_with_runtime(&context, &h2_config, &tls_manager)
        });
        
        match connection_and_request_task.collect() {
            Ok(Ok((status, headers, body))) => {
                Self::handle_successful_response_static(sender, status, headers, body);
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
        body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        // Emit headers
        emit!(sender, HttpChunk::Headers(status, headers));
        
        // Handle runtime detection and streaming
        let runtime_handle = tokio::runtime::Handle::try_current();
        match runtime_handle {
            Ok(handle) => {
                Self::stream_with_existing_runtime_static(sender, &handle, body);
            }
            Err(_) => {
                Self::stream_with_new_runtime_static(sender, body);
            }
        }
    }

    /// Stream response using cooperative processing (no runtime needed)
    fn stream_with_existing_runtime_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        _handle: &tokio::runtime::Handle, // Not used in cooperative version
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        // Elite polling backoff - same pattern as existing H2 connection.rs
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();
        
        // Process body cooperatively
        Self::process_body_stream_cooperative(sender, &mut body, &mut cx, &backoff);
        Self::process_trailers_cooperative(sender, &mut body, &mut cx, &backoff);
        emit!(sender, HttpChunk::End);
    }

    /// Stream response using cooperative processing (no runtime creation)
    fn stream_with_new_runtime_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        // No runtime creation - use cooperative processing directly
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();
        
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
                }
                Poll::Ready(Some(Err(e))) => {
                    emit!(sender, HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => break,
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
                    break;
                }
                Poll::Ready(Ok(None)) => break,
                Poll::Ready(Err(e)) => {
                    emit!(sender, HttpChunk::Error(format!("Trailers error: {e}")));
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    /// Execute request with cooperative processing (no runtime needed)
    fn execute_with_runtime(
        context: &RequestExecutionContext<'_>,
        h2_config: &H2Config,
        tls_manager: &TlsManager,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Convert async execution to cooperative processing
        Self::execute_with_cooperative_runtime(context, h2_config, tls_manager)
    }

    /// Execute H2 request cooperatively without async/await or `block_on`
    fn execute_with_cooperative_runtime(
        context: &RequestExecutionContext<'_>,
        h2_config: &H2Config,
        tls_manager: &TlsManager,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Execute directly with cooperative polling - no nested threading
        Self::create_h2_connection_cooperative(context.clone(), h2_config, tls_manager)
    }

    /// Create H2 connection cooperatively
    fn create_h2_connection_cooperative(
        context: RequestExecutionContext<'_>,
        h2_config: &H2Config,
        tls_manager: &TlsManager,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Elite polling setup
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        // Create appropriate stream based on scheme - no double connection
        let h2_stream = if context.url.scheme() == "https" {
            // Use reusable TLS manager with cooperative polling
            let mut tls_future = Box::pin(tls_manager.create_connection(context.host, context.port));
            
            // Cooperative polling until TLS connection is ready
            let tls_stream = loop {
                match tls_future.as_mut().poll(&mut cx) {
                    Poll::Ready(Ok(stream)) => break stream,
                    Poll::Ready(Err(e)) => return Err(format!("TLS connection failed for {}:{}: {e}", context.host, context.port)),
                    Poll::Pending => backoff.snooze(), // Cooperative yield
                }
            };
            
            H2Stream::Tls(Box::new(tls_stream))
        } else {
            // Use blocking TCP connection and convert to tokio stream
            let tcp_addr = format!("{}:{}", context.host, context.port);
            
            // Parse the address first 
            let parsed_addr: std::net::SocketAddr = tcp_addr.parse()
                .map_err(|e| format!("Invalid address {tcp_addr}: {e}"))?;
            
            // Use std::net blocking connection (no tokio runtime required)
            let std_stream = std::net::TcpStream::connect(parsed_addr)
                .map_err(|e| format!("TCP connection failed for {}:{}: {e}", context.host, context.port))?;
            
            // Convert blocking stream to tokio stream
            std_stream.set_nonblocking(true)
                .map_err(|e| format!("Failed to set non-blocking: {e}"))?;
            
            let tcp_stream = tokio::net::TcpStream::from_std(std_stream)
                .map_err(|e| format!("Failed to convert to tokio stream: {e}"))?;
                
            H2Stream::Plain(tcp_stream)
        };

        // Execute H2 request cooperatively
        Self::execute_h2_request_cooperative(h2_stream, h2_config, context, &mut cx, &backoff)
    }

    /// Execute H2 request cooperatively with given stream
    fn execute_h2_request_cooperative(
        stream: H2Stream,
        h2_config: &H2Config,
        context: RequestExecutionContext<'_>,
        cx: &mut Context,
        backoff: &Backoff,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        // Build HTTP request
        let mut http_request = http::Request::builder()
            .method(context.method)
            .uri(context.uri)
            .body(())
            .map_err(|e| format!("Request build error: {e}"))?;
        *http_request.headers_mut() = context.headers;
        
        // Configure H2 client with settings
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_frame_size(h2_config.max_frame_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
            .enable_push(h2_config.enable_push);
        
        // Perform H2 handshake cooperatively based on stream type
        match stream {
            H2Stream::Plain(tcp_stream) => {
                let mut handshake_future = Box::pin(h2_builder.handshake(tcp_stream));
                
                let (h2_client, connection) = loop {
                    match handshake_future.as_mut().poll(cx) {
                        Poll::Ready(Ok((client, conn))) => break (client, conn),
                        Poll::Ready(Err(e)) => return Err(format!("H2 handshake error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                };
                
                // Spawn connection driver
                spawn_task(move || {
                    H2Strategy::drive_h2_connection(connection);
                });
                
                Self::send_h2_request_cooperative(h2_client, http_request, context.body_bytes, cx, backoff)
            }
            H2Stream::Tls(tls_stream) => {
                let mut handshake_future = Box::pin(h2_builder.handshake(*tls_stream));
                
                let (h2_client, connection) = loop {
                    match handshake_future.as_mut().poll(cx) {
                        Poll::Ready(Ok((client, conn))) => break (client, conn),
                        Poll::Ready(Err(e)) => return Err(format!("H2 handshake error: {e}")),
                        Poll::Pending => backoff.snooze(),
                    }
                };
                
                // Spawn connection driver
                spawn_task(move || {
                    H2Strategy::drive_h2_connection_tls(connection);
                });
                
                Self::send_h2_request_cooperative(h2_client, http_request, context.body_bytes, cx, backoff)
            }
        }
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
                Poll::Ready(Ok(())) => break,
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
                Poll::Ready(Ok(resp)) => break resp,
                Poll::Ready(Err(e)) => return Err(format!("Response error: {e}")),
                Poll::Pending => backoff.snooze(),
            }
        };
            
        Ok((response.status(), response.headers().clone(), response.into_body()))
    }

    /// Drive H2 connection for plain TCP
    fn drive_h2_connection(
        mut connection: h2::client::Connection<tokio::net::TcpStream>,
    ) {
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        loop {
            match Pin::new(&mut connection).poll(&mut cx) {
                Poll::Ready(Ok(()) | Err(_)) => break,
                Poll::Pending => backoff.snooze(),
            }
        }
    }

    /// Drive H2 connection for TLS
    fn drive_h2_connection_tls(
        mut connection: h2::client::Connection<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>,
    ) {
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        loop {
            match Pin::new(&mut connection).poll(&mut cx) {
                Poll::Ready(Ok(()) | Err(_)) => break,
                Poll::Pending => backoff.snooze(),
            }
        }
    }


}

impl ProtocolStrategy for H2Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        let h2_config = self.config.clone();
        
        // Extract connection details and convert request
        let connection_info = Self::extract_connection_info(&request);
        let (method, uri, headers, body_bytes) = match Self::convert_request_components(&request) {
            Ok(components) => components,
            Err(error_response) => return *error_response,
        };

        // Create streaming response using dedicated thread
        let tls_manager_clone = self.tls_manager.clone();
        let runtime_handle_clone = self.runtime_handle.clone();
        let chunk_stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            let request_params = ThreadRequestParams {
                method,
                uri,
                headers,
                body_bytes,
            };
            Self::execute_request_in_thread_static(&sender, connection_info, request_params, h2_config, tls_manager_clone, runtime_handle_clone);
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