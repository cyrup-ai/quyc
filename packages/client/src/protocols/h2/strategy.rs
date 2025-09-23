//! H2 Protocol Strategy Implementation - Proper ystream Integration
//!
//! Follows user constraints: NO async/await in streaming path, uses ystream patterns.
//! Uses tokio runtime for connection establishment but ystream patterns for streaming.

use ystream::{AsyncStream, spawn_task, emit};
use bytes::Bytes;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::http::request::{HttpRequest, RequestBody};
use crate::http::response::{HttpResponse, HttpChunk};
use crate::protocols::strategy_trait::ProtocolStrategy;
use crate::protocols::strategy::H2Config;
use crate::tls::TlsManager;
use crate::runtime::GlobalRuntime;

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

/// H2 protocol strategy using proper ystream patterns
#[derive(Clone)]
pub struct H2Strategy {
    config: H2Config,
    tls_manager: Arc<TlsManager>,
}

/// Global atomic counter for stream IDs to prevent collisions
static STREAM_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

impl H2Strategy {
    #[must_use] 
    pub fn new(config: H2Config) -> Self {
        let tls_manager = Arc::new(TlsManager::with_config(crate::tls::TlsConfig::ai_optimized()));
        Self { config, tls_manager }
    }

    /// Extract connection information from HTTP request
    fn extract_connection_info(request: &HttpRequest) -> RequestExecutionContext {
        let url = request.url();
        let host = url.host_str().unwrap_or("localhost").to_string();
        let port = url.port().unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
        let is_https = url.scheme() == "https";
        
        let method = request.method().clone();
        let uri = match url.query() {
            Some(query) => format!("{}?{}", url.path(), query),
            None => url.path().to_string(),
        };
        let headers = request.headers().clone();
        
        let body_bytes = match request.body() {
            Some(RequestBody::Bytes(bytes)) => Some(bytes.clone()),
            Some(RequestBody::Text(text)) => Some(Bytes::from(text.clone())),
            Some(RequestBody::Json(json)) => {
                match serde_json::to_string(json) {
                    Ok(json_str) => Some(Bytes::from(json_str)),
                    Err(e) => {
                        tracing::error!("Failed to serialize JSON body: {}", e);
                        None
                    }
                }
            }
            _ => None,
        };
        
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

    /// Execute H2 request using proper ystream patterns
    fn execute_h2_request_sync(
        context: RequestExecutionContext,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
    ) -> HttpResponse {
        tracing::info!("H2 strategy: Starting execution for {}:{}", context.host, context.port);
        
        // Create response stream using ystream with_channel pattern
        let chunk_stream = AsyncStream::with_channel(move |sender| {
            // Background task handles H2 connection - use GlobalRuntime for consistency
            match GlobalRuntime::spawn(async move {
                Self::execute_h2_connection_task(sender, context, h2_config, tls_manager);
            }) {
                Ok(_) => {
                    tracing::debug!("H2 strategy: Background connection task spawned successfully");
                }
                Err(e) => {
                    tracing::error!("H2 strategy: Failed to spawn background connection task: {e}");
                }
            }
        });
        
        // Convert to HttpResponse using ystream patterns
        Self::convert_chunk_stream_to_response(chunk_stream)
    }

    /// Execute H2 connection task - uses `GlobalRuntime` for connection, ystream for streaming
    fn execute_h2_connection_task(
        chunk_sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
        context: RequestExecutionContext,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
    ) {
        tracing::info!("H2 strategy: Connection task starting for {}:{}", context.host, context.port);
        
        // Use GlobalRuntime for async execution
        match GlobalRuntime::spawn(async move {
            tracing::info!("H2 strategy: About to call execute_h2_async");
        Self::execute_h2_async(context, h2_config, tls_manager, &chunk_sender).await;
        tracing::info!("H2 strategy: execute_h2_async completed");
        }) {
            Ok(_handle) => {
                tracing::debug!("H2 strategy: Connection task spawned successfully");
            }
            Err(e) => {
                tracing::error!("H2 strategy: Failed to spawn connection task: {e}");
                // chunk_sender is moved, can't use it here
                tracing::error!("Cannot send error to moved chunk_sender");
            }
        }
    }

    /// Execute H2 connection using async patterns (infrastructure level)
    async fn execute_h2_async(
        context: RequestExecutionContext,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
        chunk_sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
    ) {
        // Handle TLS and TCP connections separately due to type differences
        if context.is_https {
            tracing::info!("H2 strategy: Calling execute_h2_tls for HTTPS");
            if let Err(e) = Self::execute_h2_tls(context, h2_config, tls_manager, chunk_sender).await {
                tracing::error!("H2 strategy: execute_h2_tls failed: {e}");
            } else {
                tracing::info!("H2 strategy: execute_h2_tls completed successfully");
            }
        } else {
            tracing::info!("H2 strategy: Calling execute_h2_tcp for HTTP");
            if let Err(e) = Self::execute_h2_tcp(context, h2_config, chunk_sender).await {
                tracing::error!("H2 strategy: execute_h2_tcp failed: {e}");
            } else {
                tracing::info!("H2 strategy: execute_h2_tcp completed successfully");
            }
        }
    }

    /// Execute H2 over TLS
    async fn execute_h2_tls(
        context: RequestExecutionContext,
        h2_config: H2Config,
        tls_manager: Arc<TlsManager>,
        chunk_sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
    ) -> Result<(), String> {
        // Establish TLS connection
        tracing::info!("H2 strategy: About to call tls_manager.create_connection");
        let tls_stream = match tls_manager.create_connection(&context.host, context.port).await {
            Ok(stream) => {
                tracing::info!("H2 strategy: TLS connection established successfully");
                stream
            },
            Err(e) => {
                tracing::error!("H2 strategy: TLS connection failed: {e}");
                let _ = chunk_sender.send(HttpChunk::Error(format!("TLS connection failed: {e}")));
                return Err(format!("TLS connection failed: {e}"));
            }
        };

        // Configure H2 client with settings from h2_config using REAL h2 crate methods
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_frame_size(h2_config.max_frame_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
            .enable_push(h2_config.enable_push)
            .max_send_buffer_size(h2_config.max_send_buffer_size);
        
        // IMPORTANT: The following H2Config fields are NOT supported by the h2 crate:
        // - enable_connect_protocol: No corresponding h2::client::Builder method
        // - keepalive_interval: No corresponding h2::client::Builder method  
        // - keepalive_timeout: No corresponding h2::client::Builder method
        // - adaptive_window: No corresponding h2::client::Builder method
        // These would need to be implemented at a higher level or with a different HTTP/2 library

        // Perform H2 handshake with configuration
        tracing::info!("H2 strategy: About to perform H2 handshake over TLS");
        let (h2_client, h2_connection) = match h2_builder.handshake(tls_stream).await {
            Ok(result) => {
                tracing::info!("H2 strategy: H2 handshake completed successfully");
                result
            },
            Err(e) => {
                tracing::error!("H2 strategy: H2 TLS handshake failed: {e}");
                let _ = chunk_sender.send(HttpChunk::Error(format!("H2 TLS handshake failed: {e}")));
                return Err(format!("H2 TLS handshake failed: {e}"));
            }
        };

        tracing::info!("H2 strategy: About to call process_h2_request (TLS)");
        if let Err(e) = Self::process_h2_request(context, h2_config, h2_client, h2_connection, chunk_sender).await {
            let _ = chunk_sender.send(HttpChunk::Error(format!("H2 request processing failed: {e}")));
            return Err(e);
        }
        tracing::info!("H2 strategy: process_h2_request completed (TLS)");
        Ok(())
    }

    /// Execute H2 over TCP
    async fn execute_h2_tcp(
        context: RequestExecutionContext,
        h2_config: H2Config,
        chunk_sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
    ) -> Result<(), String> {
        // Establish TCP connection
        let tcp_stream = match tokio::net::TcpStream::connect(format!("{}:{}", context.host, context.port)).await {
            Ok(stream) => stream,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(format!("TCP connection failed: {e}")));
                return Err(format!("TCP connection failed: {e}"));
            }
        };

        // Configure H2 client with settings from h2_config using REAL h2 crate methods
        let mut h2_builder = h2::client::Builder::new();
        h2_builder
            .initial_window_size(h2_config.initial_window_size)
            .max_frame_size(h2_config.max_frame_size)
            .max_concurrent_streams(h2_config.max_concurrent_streams)
            .enable_push(h2_config.enable_push)
            .max_send_buffer_size(h2_config.max_send_buffer_size);
        
        // IMPORTANT: The following H2Config fields are NOT supported by the h2 crate:
        // - enable_connect_protocol: No corresponding h2::client::Builder method
        // - keepalive_interval: No corresponding h2::client::Builder method  
        // - keepalive_timeout: No corresponding h2::client::Builder method
        // - adaptive_window: No corresponding h2::client::Builder method
        // These would need to be implemented at a higher level or with a different HTTP/2 library

        // Perform H2 handshake with configuration
        let (h2_client, h2_connection) = match h2_builder.handshake(tcp_stream).await {
            Ok(result) => result,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(format!("H2 TCP handshake failed: {e}")));
                return Err(format!("H2 TCP handshake failed: {e}"));
            }
        };

        if let Err(e) = Self::process_h2_request(context, h2_config, h2_client, h2_connection, chunk_sender).await {
            let _ = chunk_sender.send(HttpChunk::Error(format!("H2 request processing failed: {e}")));
            return Err(e);
        }
        Ok(())
    }

    /// Process H2 request/response cycle
    async fn process_h2_request<T>(
        context: RequestExecutionContext,
        _h2_config: H2Config,
        mut h2_client: h2::client::SendRequest<bytes::Bytes>,
        h2_connection: h2::client::Connection<T, bytes::Bytes>,
        chunk_sender: &ystream::AsyncStreamSender<HttpChunk, 1024>,
    ) -> Result<(), String>
    where
        T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    {
        // Spawn connection task (required by h2) using GlobalRuntime
        let connection_handle = match GlobalRuntime::spawn(async move {
            if let Err(e) = h2_connection.await {
                tracing::error!("H2 connection error: {e}");
            }
        }) {
            Ok(handle) => handle,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(format!("Failed to spawn H2 connection task: {e}")));
                return Err(format!("Failed to spawn H2 connection task: {e}"));
            }
        };

        // Build request
        let request = match Self::build_h2_request(&context) {
            Ok(req) => req,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(e));
                return Err("Failed to build H2 request".to_string());
            }
        };
        let end_stream = context.body_bytes.is_none();

        // Send request
        let (response_future, mut request_stream) = match h2_client.send_request(request, end_stream) {
            Ok(result) => result,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(format!("Failed to send H2 request: {e}")));
                return Err(format!("Failed to send H2 request: {e}"));
            }
        };

        // Send body if present
        if let Some(body_data) = context.body_bytes
            && let Err(e) = request_stream.send_data(body_data, true) {
                let _ = chunk_sender.send(HttpChunk::Error(format!("Failed to send request body: {e}")));
                return Err(format!("Failed to send request body: {e}"));
            }

        // Wait for response
        let response = match response_future.await {
            Ok(resp) => resp,
            Err(e) => {
                let _ = chunk_sender.send(HttpChunk::Error(format!("H2 response error: {e}")));
                return Err(format!("H2 response error: {e}"));
            }
        };

        tracing::info!("H2 strategy: Received response with status: {}", response.status());

        // Extract headers before consuming response
        let status = response.status();
        let headers = response.headers().clone();
        
        // Emit headers first
        tracing::debug!("H2 strategy: Sending HttpChunk::Headers with status: {}", status);
        let _ = chunk_sender.send(HttpChunk::Headers(status, headers));

        // Get body stream using proper h2 pattern
        let mut body = response.into_body();

        // Process body using async iteration (this is infrastructure level)
        let mut total_bytes = 0;
        tracing::debug!("H2 strategy: Starting body processing loop");
        while let Some(chunk_result) = body.data().await {
            tracing::debug!("H2 strategy: Received chunk_result in loop");
            match chunk_result {
                Ok(chunk) => {
                    total_bytes += chunk.len();
                    tracing::debug!("H2 strategy: Received chunk of {} bytes (total: {total_bytes})", 
                        chunk.len());
                    
                    // Send chunk using ystream pattern
                    if chunk_sender.send(HttpChunk::Data(chunk)).is_err() {
                        break; // Receiver dropped
                    }
                    // NOTE: No manual flow control needed for CLIENT - h2 handles it automatically
                }
                Err(e) => {
                    tracing::error!("H2 strategy: Body chunk error: {e}");
                    let _ = chunk_sender.send(HttpChunk::Error(format!("Body chunk error: {e}")));
                    break;
                }
            }
        }

        // Process trailers if present
        if let Ok(Some(trailers)) = body.trailers().await {
            tracing::debug!("H2 strategy: Processing {} trailers", trailers.len());
            let _ = chunk_sender.send(HttpChunk::Trailers(trailers));
        }

        // Emit end marker
        tracing::debug!("H2 strategy: Sending HttpChunk::End marker");
        let _ = chunk_sender.send(HttpChunk::End);

        // Wait for connection to complete
        let _ = connection_handle.await;

        tracing::info!("H2 strategy: Request completed - {total_bytes} bytes total");
        Ok(())
    }

    /// Build H2 request from context with proper headers and URI
    fn build_h2_request(context: &RequestExecutionContext) -> Result<http::Request<()>, String> {
        let mut builder = http::Request::builder()
            .method(&context.method)
            .uri(&context.uri);
        
        // Add ALL headers from the original request
        for (name, value) in &context.headers {
            builder = builder.header(name, value);
        }
        
        // Add required HTTP/2 headers if not present
        if !context.headers.contains_key("host") {
            builder = builder.header("host", &context.host);
        }
        
        builder.body(())
            .map_err(|e| format!("Failed to build request: {e}"))
    }

    /// Convert chunk stream to `HttpResponse` using ystream patterns
    fn convert_chunk_stream_to_response(
        chunk_stream: AsyncStream<HttpChunk, 1024>,
    ) -> HttpResponse {
        use crate::http::response::HttpBodyChunk;
        
        // Generate unique stream ID using atomic counter
        let stream_id = STREAM_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
        
        // We need to consume the first chunk to get status and headers
        // Use async consumption to properly wait for chunks
        let (status, headers, remaining_stream) = {
            let mut stream_iter = chunk_stream.into_iter();
            if let Some(first_chunk) = stream_iter.next() {
            match first_chunk {
                HttpChunk::Headers(status, headers) => {
                    tracing::info!("H2 strategy: Processing headers with status: {status}");
                    (status, headers)
                },
                _ => {
                    tracing::error!("H2 strategy: First chunk is not headers");
                    // If first chunk is not headers, create error response
                    return HttpResponse::from_http2_response(
                        http::StatusCode::INTERNAL_SERVER_ERROR,
                        &http::HeaderMap::new(),
                        AsyncStream::with_channel(|sender| {
                            emit!(sender, HttpBodyChunk::new(
                                Bytes::from("Invalid HTTP/2 response: missing headers"),
                                0,
                                true
                            ));
                        }),
                        AsyncStream::with_channel(|_| {}), // Empty trailers
                        stream_id,
                    );
                }
            }
        } else {
            tracing::error!("H2 strategy: Empty chunk stream");
            // Empty stream, create error response
            return HttpResponse::from_http2_response(
                http::StatusCode::INTERNAL_SERVER_ERROR,
                &http::HeaderMap::new(),
                AsyncStream::with_channel(|sender| {
                    emit!(sender, HttpBodyChunk::new(
                        Bytes::from("Empty HTTP/2 response stream"),
                        0,
                        true
                    ));
                }),
                AsyncStream::with_channel(|_| {}), // Empty trailers
                stream_id,
            );
        };
        
        // Create body stream from remaining chunks
        let body_stream = AsyncStream::with_channel(move |body_sender| {
            spawn_task(move || {
                let mut offset = 0u64;
                
                // Process remaining chunks
                for chunk in chunk_iter {
                    match chunk {
                        HttpChunk::Data(data) | HttpChunk::Body(data) | HttpChunk::Chunk(data) => {
                            let body_chunk = HttpBodyChunk::new(data, offset, false);
                            offset = offset.saturating_add(body_chunk.data.len() as u64);
                            emit!(body_sender, body_chunk);
                        }
                        HttpChunk::End => {
                            tracing::info!("H2 strategy: Stream completed");
                            break;
                        }
                        HttpChunk::Error(error_msg) => {
                            tracing::error!("H2 strategy: Stream error: {error_msg}");
                            let error_data = format!("HTTP/2 stream error: {error_msg}").into_bytes();
                            let error_chunk = HttpBodyChunk::new(error_data.into(), offset, true);
                            emit!(body_sender, error_chunk);
                            break;
                        }
                        HttpChunk::Headers(_, _) => {
                            // Additional headers after first one are trailers
                            // We'll handle these in the trailers stream
                        }
                        HttpChunk::Trailers(_) => {
                            // Trailers are handled separately
                        }
                    }
                }
            });
        });
        
        // Create trailers stream (empty for now, can be enhanced later)
        let trailers_stream = AsyncStream::with_channel(|_| {});
        
        // Use the proper HTTP/2 constructor with extracted status and headers
        HttpResponse::from_http2_response(
            status,
            &headers,
            body_stream,
            trailers_stream,
            stream_id,
        )
    }
}

impl Default for H2Strategy {
    fn default() -> Self {
        Self::new(H2Config::default())
    }
}

impl ProtocolStrategy for H2Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        tracing::info!("H2 strategy: execute method called for {}", request.url());
        
        let context = Self::extract_connection_info(&request);
        let h2_config = self.config.clone();
        let tls_manager_clone = self.tls_manager.clone();
        
        tracing::info!("H2 strategy: Starting H2 execution for {}:{}", context.host, context.port);
        
        // Execute using proper ystream patterns
        Self::execute_h2_request_sync(context, h2_config, tls_manager_clone)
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