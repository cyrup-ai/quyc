//! H2 Protocol Strategy Implementation
//!
//! Uses existing `H2Connection` infrastructure with thread-spawned streaming patterns.
//! Follows async-stream architecture: `std::thread::spawn` + emit! (NO async/await).

use ystream::{AsyncStream, emit};
use bytes::Bytes;
use tokio::net::TcpStream;

use crate::http::request::{HttpRequest, RequestBody};
use crate::http::response::{HttpResponse, HttpChunk};
use crate::protocols::strategy_trait::ProtocolStrategy;
use crate::protocols::response_converter::convert_http_chunks_to_response;
use crate::protocols::strategy::H2Config;

/// Request execution context for H2 protocol
///
/// Groups request parameters to reduce function parameter count
/// for internal `execute_with_runtime` function.
#[derive(Debug)]
struct RequestExecutionContext<'a> {
    url: &'a url::Url,
    host: &'a str,
    port: u16,
    method: &'a http::Method,
    uri: &'a str,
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
}

impl H2Strategy {
    #[must_use] 
    pub fn new(config: H2Config) -> Self {
        Self { config }
    }
}

impl Default for H2Strategy {
    fn default() -> Self {
        Self::new(H2Config::default())
    }
}

impl H2Strategy {
    /// Create connection based on URL scheme
    async fn create_connection(url: &url::Url, host: &str, port: u16) -> Result<H2Stream, String> {
        if url.scheme() == "https" {
            let tls_manager = crate::tls::TlsManager::new();
            let tls_stream = tls_manager
                .create_connection(host, port)
                .await
                .map_err(|e| format!("TLS connection error: {e:?}"))?;
            Ok(H2Stream::Tls(Box::new(tls_stream)))
        } else {
            let tcp_stream = TcpStream::connect((host, port))
                .await
                .map_err(|e| format!("TCP connection error: {e:?}"))?;
            Ok(H2Stream::Plain(tcp_stream))
        }
    }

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
        sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
        connection_info: ConnectionInfo,
        method: http::Method,
        uri: String,
        headers: http::HeaderMap,
        body_bytes: Option<Bytes>,
        h2_config: H2Config,
    ) {
        use ystream::spawn_task;
        
        let connection_and_request_task = spawn_task(move || {
            let context = RequestExecutionContext {
                url: &connection_info.url,
                host: &connection_info.host,
                port: connection_info.port,
                method: &method,
                uri: &uri,
                headers,
                body_bytes,
            };
            Self::execute_with_runtime(context, &h2_config)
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
        sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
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

    /// Stream response using existing runtime handle
    fn stream_with_existing_runtime_static(
        sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
        handle: &tokio::runtime::Handle,
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        handle.block_on(async move {
            Self::process_body_stream_static(&sender, &mut body).await;
            Self::process_trailers_static(&sender, &mut body).await;
            emit!(sender, HttpChunk::End);
        });
    }

    /// Stream response by creating new runtime
    fn stream_with_new_runtime_static(
        sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
        mut body: h2::RecvStream,
    ) {
        use ystream::emit;
        
        match tokio::runtime::Runtime::new() {
            Ok(rt) => {
                rt.block_on(async move {
                    Self::process_body_stream_static(&sender, &mut body).await;
                    Self::process_trailers_static(&sender, &mut body).await;
                    emit!(sender, HttpChunk::End);
                });
            }
            Err(e) => {
                emit!(sender, HttpChunk::Error(format!("Runtime creation failed: {e}")));
            }
        }
    }

    /// Process body stream data chunks
    async fn process_body_stream_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use ystream::emit;
        
        loop {
            match body.data().await {
                Some(Ok(chunk)) => {
                    emit!(sender, HttpChunk::Data(chunk));
                }
                Some(Err(e)) => {
                    emit!(sender, HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                None => break,
            }
        }
    }

    /// Process response trailers
    async fn process_trailers_static(
        sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
        body: &mut h2::RecvStream,
    ) {
        use ystream::emit;
        
        match body.trailers().await {
            Ok(Some(trailers)) => emit!(sender, HttpChunk::Trailers(trailers)),
            Ok(None) => {} // No trailers
            Err(e) => emit!(sender, HttpChunk::Error(format!("Trailers error: {e}"))),
        }
    }

    /// Execute request with proper runtime handling (no duplication)
    fn execute_with_runtime(
        context: RequestExecutionContext<'_>,
        h2_config: &H2Config,
    ) -> Result<(http::StatusCode, http::HeaderMap, h2::RecvStream), String> {
        let execute_async = async {
            // Create connection (HTTPS vs HTTP abstracted)
            let stream = Self::create_connection(context.url, context.host, context.port).await?;
            
            // Execute H2 request (same logic for both connection types)
            Self::execute_h2_request(stream, h2_config, context.method, context.uri, context.headers, context.body_bytes).await
        };

        // Use existing runtime handle if available, create minimal runtime only if needed
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.block_on(execute_async)
        } else {
            let rt = tokio::runtime::Runtime::new()
                .map_err(|e| format!("Failed to create runtime: {e}"))?;
            rt.block_on(execute_async)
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
        let chunk_stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            Self::execute_request_in_thread_static(sender, connection_info, method, uri, headers, body_bytes, h2_config);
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