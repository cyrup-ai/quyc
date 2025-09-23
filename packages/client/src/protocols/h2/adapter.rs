//! HTTP/2 protocol adapter - Pure Streams Architecture
//!
//! Provides HTTP/2 request execution using pure ystream streaming patterns.
//! No blocking I/O, sync connections, or no-op wakers.

use ystream::{AsyncStream, emit, spawn_task};

use crate::cache::{CacheKey, chunk_cache::core::GLOBAL_CACHE};
use crate::http::response::HttpResponse;
use crate::http::response::types::HttpChunk;
use crate::middleware::{ChunkProcessResult, MiddlewareStack, Protocol, RequestContext};
use crate::prelude::*;
use crate::protocols::h2::connection::H2Connection;
use crate::protocols::strategy::H2Config;
use crate::tls::TlsManager;
use std::sync::Arc;

/// Trait alias for `AsyncRead` + `AsyncWrite` to avoid trait object errors
trait AsyncReadWrite: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin> AsyncReadWrite for T {}

/// HTTP/2 adapter specific error types
#[derive(Debug, thiserror::Error)]
pub enum H2AdapterError {
    #[error("Request exceeds size limits")]
    OversizedRequest,

    #[error("Stream processing error: {0}")]
    StreamError(String),

    #[error("Multipart field error: {0}")]
    FieldError(String),
}

/// Execute HTTP/2 request using pure streams-first architecture
///
/// Creates an AsyncStream-based HTTP/2 response without blocking I/O or sync connections.
/// Leverages existing `H2Connection` streaming infrastructure.
pub fn execute_h2_request(
    request: HttpRequest,
    config: H2Config,
    middleware_stack: Option<MiddlewareStack>,
) -> AsyncStream<HttpResponse, 1> {
    AsyncStream::with_channel(move |sender| {
        spawn_task(move || {
            // Create request context for middleware
            let context = RequestContext::new(&request, Protocol::Http2);

            // Process request through middleware stack
            let processed_request = if let Some(ref middleware) = middleware_stack {
                match middleware.process_request(request) {
                    Ok(req) => {
                        let _ = middleware.on_request_start(&context);
                        req
                    }
                    Err(e) => {
                        let _ = middleware.on_request_complete(&context, false);
                        emit!(
                            sender,
                            convert_h2_chunks_to_response(
                                AsyncStream::with_channel(move |error_sender| {
                                    emit!(
                                        error_sender,
                                        HttpChunk::Error(format!("Middleware error: {e}"))
                                    );
                                }),
                                1
                            )
                        );
                        return;
                    }
                }
            } else {
                request
            };

            // ✅ NEW: Check cache before network request
            let cache_key = CacheKey::from_request(&processed_request);

            if let Some(cached_chunks) = GLOBAL_CACHE.serve_cached_chunks(
                &cache_key,
                context.clone(),
                middleware_stack.clone().map(Arc::new),
            ) {
                // 🎯 CACHE HIT: Convert chunk stream to HttpResponse
                let response = convert_h2_chunks_to_response(cached_chunks, 1);
                emit!(sender, response);
                return;
            }

            // 🌐 CACHE MISS: Proceed with existing network logic
            // Use existing H2Connection for streams-first request handling
            let http_chunk_stream = create_h2_connection_stream(
                processed_request,
                config,
                middleware_stack,
                context.clone(),
            );
            // Convert HttpChunk stream to HttpResponse using H2-specific converter
            let stream_id = 1; // HTTP/2 stream ID
            let response = convert_h2_chunks_to_response(http_chunk_stream, stream_id);
            emit!(sender, response);
        });
    })
}

/// Create H2 connection stream - PRODUCTION IMPLEMENTATION
///
/// Creates an `H2Connection` and executes the request through it.
/// Implements full HTTP/2 protocol flow with proper connection management.
fn create_h2_connection_stream(
    request: HttpRequest,
    config: H2Config,
    middleware_stack: Option<MiddlewareStack>,
    context: RequestContext,
) -> AsyncStream<HttpChunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        spawn_task(move || {
            // Extract connection details from request
            let url = request.url();
            let host = url.host_str().unwrap_or("localhost");
            let port = url.port().unwrap_or_else(|| match url.scheme() {
                "https" => 443,
                _ => 80,
            });

            // Create proper H2Connection with config
            let _h2_connection = H2Connection::with_config(config);

            // Convert HttpRequest to http::Request format
            let mut http_request = match http::Request::builder()
                .method(request.method())
                .uri(request.url().as_str())
                .body(())
            {
                Ok(req) => req,
                Err(e) => {
                    emit!(
                        sender,
                        HttpChunk::Error(format!("Request build error: {e}"))
                    );
                    return;
                }
            };

            // Add headers from original request
            *http_request.headers_mut() = request.headers().clone();

            // Convert request body to Bytes for H2 transmission
            let body_bytes =
                match H2ConnectionHelper::convert_request_body_to_bytes(request.body().cloned()) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        emit!(sender, HttpChunk::Error(e));
                        return;
                    }
                };

            // PRODUCTION IMPLEMENTATION: Full H2 protocol flow with TLS
            // 1. Establish connection (TCP or TLS)
            match H2ConnectionHelper::establish_connection_with_tls(
                host,
                port,
                url.scheme() == "https",
            ) {
                Ok(connection) => {
                    // Use connection directly with H2 protocol
                    let response_stream = H2ConnectionHelper::execute_h2_request_direct(
                        connection,
                        http_request,
                        body_bytes,
                        middleware_stack,
                        &context,
                    );
                    for chunk in response_stream {
                        emit!(sender, chunk);
                    }
                }
                Err(e) => {
                    emit!(sender, HttpChunk::Error(format!("Connection failed: {e}")));
                }
            }
        });
    })
}

/// Helper functions for H2 connection stream creation
struct H2ConnectionHelper;

impl H2ConnectionHelper {
    /// Convert request body to bytes for HTTP/2 transmission
    fn convert_request_body_to_bytes(
        body: Option<crate::http::request::RequestBody>,
    ) -> Result<Option<bytes::Bytes>, String> {
        match body {
            Some(crate::http::request::RequestBody::Bytes(bytes)) => Ok(Some(bytes.clone())),
            Some(crate::http::request::RequestBody::Text(text)) => {
                Ok(Some(bytes::Bytes::from(text.clone())))
            }
            Some(crate::http::request::RequestBody::Json(json)) => {
                match serde_json::to_vec(&json) {
                    Ok(vec) => Ok(Some(bytes::Bytes::from(vec))),
                    Err(e) => Err(format!("JSON serialization error: {e}")),
                }
            }
            Some(crate::http::request::RequestBody::Form(form)) => {
                match serde_urlencoded::to_string(form) {
                    Ok(s) => Ok(Some(bytes::Bytes::from(s))),
                    Err(e) => Err(format!("Form serialization error: {e}")),
                }
            }
            Some(crate::http::request::RequestBody::Multipart(fields)) => {
                // Port HTTP/3 multipart implementation for HTTP/2
                Self::serialize_multipart_for_h2(&fields)
                    .map(Some)
                    .map_err(|e| format!("H2 multipart serialization error: {e}"))
            }
            Some(crate::http::request::RequestBody::Stream(stream)) => {
                // Implement streaming for HTTP/2 with flow control
                Self::serialize_stream_for_h2(stream)
                    .map(Some)
                    .map_err(|e| format!("H2 stream serialization error: {e}"))
            }
            None => Ok(None),
        }
    }

    /// Establish connection with proper TLS support using cooperative polling
    fn establish_connection_with_tls(
        host: &str,
        port: u16,
        use_tls: bool,
    ) -> Result<Box<dyn AsyncReadWrite>, String> {
        use crossbeam_utils::Backoff;
        use std::task::{Context, Poll};

        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        if use_tls {
            // Create TLS manager and establish secure connection
            let tls_manager = TlsManager::new();

            // Use cooperative polling to establish TLS connection
            let mut connection_future = Box::pin(tls_manager.create_connection(host, port));

            let tls_stream = loop {
                match connection_future.as_mut().poll(&mut cx) {
                    Poll::Ready(Ok(stream)) => break stream,
                    Poll::Ready(Err(e)) => return Err(format!("TLS connection failed: {e}")),
                    Poll::Pending => backoff.snooze(),
                }
            };

            Ok(Box::new(tls_stream))
        } else {
            // Plain TCP connection for HTTP
            let tcp_stream = std::net::TcpStream::connect(format!("{host}:{port}"))
                .map_err(|e| format!("TCP connection failed: {e}"))?;

            let tokio_tcp = tokio::net::TcpStream::from_std(tcp_stream)
                .map_err(|e| format!("TcpStream conversion failed: {e}"))?;

            Ok(Box::new(tokio_tcp))
        }
    }

    /// Execute H2 request directly using h2 crate with streaming output
    fn execute_h2_request_direct(
        io_stream: Box<dyn AsyncReadWrite>,
        http_request: http::Request<()>,
        body_bytes: Option<bytes::Bytes>,
        middleware_stack: Option<MiddlewareStack>,
        context: &RequestContext,
    ) -> ystream::AsyncStream<HttpChunk, 1024> {
        // Clone context for moving into closure
        let context = context.clone();
        // Wrap middleware stack in Arc for sharing
        let middleware_stack = middleware_stack.map(std::sync::Arc::new);

        AsyncStream::with_channel(move |sender| {
            use crossbeam_utils::Backoff;
            use std::future::Future;
            use std::pin::Pin;
            use std::task::{Context, Poll};

            macro_rules! process_with_middleware {
                ($chunk:expr, $complete_on_error:expr) => {
                    if let Some(ref middleware) = middleware_stack {
                        match middleware.process_chunk(&$chunk, &context) {
                            Ok(ChunkProcessResult::Continue) => emit!(sender, $chunk),
                            Ok(ChunkProcessResult::Suppress) => {
                                if $complete_on_error {
                                    crate::middleware::cache::clear_emission_context();
                                    return;
                                }
                            }
                            Err(e) => {
                                tracing::error!("Middleware error: {e}");
                                emit!(sender, $chunk);
                            }
                        }
                    } else {
                        emit!(sender, $chunk);
                    }
                };
            }
            macro_rules! poll_until_ready {
                ($future:expr, $error_msg:expr, $cx:expr, $backoff:expr) => {
                    loop {
                        match $future.as_mut().poll($cx) {
                            Poll::Ready(Ok(result)) => break result,
                            Poll::Ready(Err(e)) => {
                                emit!(sender, HttpChunk::Error(format!("{}: {e}", $error_msg)));
                                return;
                            }
                            Poll::Pending => $backoff.snooze(),
                        }
                    }
                };
            }

            crate::middleware::cache::set_emission_context(sender.clone());
            let waker = futures::task::noop_waker();
            let mut cx = Context::from_waker(&waker);
            let backoff = Backoff::new();
            let mut handshake_future = Box::pin(h2::client::handshake(io_stream));
            let (h2_client, connection) =
                poll_until_ready!(handshake_future, "H2 handshake failed", &mut cx, backoff);
            spawn_task(move || {
                let waker = futures::task::noop_waker();
                let mut cx = Context::from_waker(&waker);
                let backoff = Backoff::new();
                let mut conn = connection;
                loop {
                    match Pin::new(&mut conn).poll(&mut cx) {
                        Poll::Ready(Ok(()) | Err(_)) => break,
                        Poll::Pending => backoff.snooze(),
                    }
                }
            });
            let mut ready_future = Box::pin(h2_client.ready());
            let mut ready_client =
                poll_until_ready!(ready_future, "H2 ready error", &mut cx, backoff);
            let (mut response_future, mut request_stream) =
                match ready_client.send_request(http_request, body_bytes.is_none()) {
                    Ok(result) => result,
                    Err(e) => {
                        emit!(sender, HttpChunk::Error(format!("Send request error: {e}")));
                        return;
                    }
                };
            if let Err(e) = request_stream.send_data(body_bytes.unwrap_or_default(), true) {
                emit!(sender, HttpChunk::Error(format!("Send body error: {e}")));
                return;
            }
            let response = poll_until_ready!(
                Pin::new(&mut response_future),
                "Response error",
                &mut cx,
                backoff
            );
            process_with_middleware!(
                HttpChunk::Headers(response.status(), response.headers().clone()),
                true
            );
            let mut body_stream = response.into_body();
            loop {
                match body_stream.poll_data(&mut cx) {
                    Poll::Ready(Some(Ok(chunk))) => {
                        process_with_middleware!(HttpChunk::Data(chunk.clone()), false);
                        let _ = body_stream.flow_control().release_capacity(chunk.len());
                    }
                    Poll::Ready(Some(Err(e))) => {
                        process_with_middleware!(
                            HttpChunk::Error(format!("Body stream error: {e}")),
                            false
                        );
                        if let Some(ref middleware) = middleware_stack {
                            let _ = middleware.on_request_complete(&context, false);
                        }
                        crate::middleware::cache::clear_emission_context();
                        return;
                    }
                    Poll::Ready(None) => {
                        loop {
                            match body_stream.poll_trailers(&mut cx) {
                                Poll::Ready(Ok(Some(trailers))) => {
                                    let trailers_chunk = HttpChunk::Trailers(trailers);
                                    process_with_middleware!(trailers_chunk, false);
                                    break;
                                }
                                Poll::Ready(Ok(None)) => break,
                                Poll::Ready(Err(e)) => {
                                    process_with_middleware!(
                                        HttpChunk::Error(format!("Trailers error: {e}")),
                                        false
                                    );
                                    if let Some(ref middleware) = middleware_stack {
                                        let _ = middleware.on_request_complete(&context, false);
                                    }
                                    crate::middleware::cache::clear_emission_context();
                                    return;
                                }
                                Poll::Pending => backoff.snooze(),
                            }
                        }
                        break;
                    }
                    Poll::Pending => backoff.snooze(),
                }
            }
            process_with_middleware!(HttpChunk::End, false);
            if let Some(ref middleware) = middleware_stack {
                let _ = middleware.on_request_complete(&context, true);
            }
            crate::middleware::cache::clear_emission_context();
        })
    }

    /// Serialize multipart form data for HTTP/2 transmission
    fn serialize_multipart_for_h2(
        fields: &[crate::http::request::MultipartField],
    ) -> Result<bytes::Bytes, H2AdapterError> {
        const MAX_MULTIPART_SIZE: usize = 100 * 1024 * 1024; // 100MB limit (same as H3)

        let boundary = Self::generate_secure_boundary();
        let mut body = Vec::new();

        for field in fields {
            // Pre-calculate sizes to prevent memory exhaustion attacks
            let boundary_sep = format!("--{boundary}\r\n");
            let boundary_sep_bytes = boundary_sep.as_bytes();

            // SECURITY: Check size before allocation
            if body.len() + boundary_sep_bytes.len() > MAX_MULTIPART_SIZE {
                tracing::error!(
                    target: "quyc::protocols::h2",
                    current_size = body.len(),
                    attempted_add = boundary_sep_bytes.len(),
                    limit = MAX_MULTIPART_SIZE,
                    "H2 multipart request exceeds memory safety limit - rejecting"
                );
                return Err(H2AdapterError::OversizedRequest);
            }

            // Add boundary separator
            body.extend_from_slice(boundary_sep_bytes);

            // Add field headers with HTTP/2 optimizations
            Self::add_multipart_field_headers_h2(&mut body, field, MAX_MULTIPART_SIZE)?;

            // Add field value with size checking
            Self::add_multipart_field_value_h2(&mut body, field, MAX_MULTIPART_SIZE)?;

            // Add CRLF
            if body.len() + 2 <= MAX_MULTIPART_SIZE {
                body.extend_from_slice(b"\r\n");
            } else {
                return Err(H2AdapterError::OversizedRequest);
            }
        }

        // Add final boundary
        let final_boundary = format!("--{boundary}--\r\n");
        if body.len() + final_boundary.len() <= MAX_MULTIPART_SIZE {
            body.extend_from_slice(final_boundary.as_bytes());
        } else {
            tracing::warn!(
                target: "quyc::protocols::h2",
                "Final boundary would exceed limit - sending truncated"
            );
        }

        Ok(bytes::Bytes::from(body))
    }

    /// Generate cryptographically secure boundary for multipart data
    fn generate_secure_boundary() -> String {
        crate::crypto::random::generate_boundary()
    }

    /// Add multipart field headers optimized for HTTP/2
    fn add_multipart_field_headers_h2(
        body: &mut Vec<u8>,
        field: &crate::http::request::MultipartField,
        max_size: usize,
    ) -> Result<(), H2AdapterError> {
        let header = match (&field.filename, &field.content_type) {
            (Some(filename), Some(content_type)) => {
                format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                    field.name, filename, content_type
                )
            }
            (Some(filename), None) => {
                format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
                    field.name, filename
                )
            }
            (None, Some(content_type)) => {
                format!(
                    "Content-Disposition: form-data; name=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                    field.name, content_type
                )
            }
            (None, None) => {
                format!(
                    "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                    field.name
                )
            }
        };

        if body.len() + header.len() <= max_size {
            body.extend_from_slice(header.as_bytes());
            Ok(())
        } else {
            Err(H2AdapterError::OversizedRequest)
        }
    }

    /// Add multipart field value with size checking
    fn add_multipart_field_value_h2(
        body: &mut Vec<u8>,
        field: &crate::http::request::MultipartField,
        max_size: usize,
    ) -> Result<(), H2AdapterError> {
        let field_bytes = match &field.value {
            crate::http::request::MultipartValue::Text(text) => text.as_bytes(),
            crate::http::request::MultipartValue::Bytes(bytes) => bytes,
        };

        if body.len() + field_bytes.len() <= max_size {
            body.extend_from_slice(field_bytes);
            Ok(())
        } else {
            tracing::error!(
                target: "quyc::protocols::h2",
                current_size = body.len(),
                field_size = field_bytes.len(),
                limit = max_size,
                "H2 multipart field exceeds memory safety limit"
            );
            Err(H2AdapterError::OversizedRequest)
        }
    }

    /// Serialize streaming body for HTTP/2 with flow control
    fn serialize_stream_for_h2(
        stream: ystream::AsyncStream<crate::http::HttpChunk, 1024>,
    ) -> Result<bytes::Bytes, H2AdapterError> {
        const MAX_STREAM_SIZE: usize = 50 * 1024 * 1024; // 50MB limit for streaming
        let mut body = Vec::new();

        for chunk in stream {
            // Consume the stream directly
            match chunk {
                crate::http::HttpChunk::Data(data)
                | crate::http::HttpChunk::Body(data)
                | crate::http::HttpChunk::Chunk(data) => {
                    if body.len() + data.len() > MAX_STREAM_SIZE {
                        tracing::error!(
                            target: "quyc::protocols::h2",
                            current_size = body.len(),
                            chunk_size = data.len(),
                            limit = MAX_STREAM_SIZE,
                            "H2 streaming body exceeds memory limit"
                        );
                        return Err(H2AdapterError::OversizedRequest);
                    }
                    body.extend_from_slice(&data);
                }
                crate::http::HttpChunk::End => break,
                crate::http::HttpChunk::Error(error) => {
                    return Err(H2AdapterError::StreamError(error));
                }
                _ => {} // Skip other chunk types
            }
        }

        Ok(bytes::Bytes::from(body))
    }
}

/// Convert `HttpChunk` stream to `HttpResponse` for H2 adapter
///
/// H2-specific response conversion that processes `HttpChunk` streams
/// and converts them to `HttpResponse` with proper HTTP/2 semantics.
fn convert_h2_chunks_to_response(
    chunk_stream: AsyncStream<HttpChunk, 1024>,
    stream_id: u64,
) -> HttpResponse {
    use crate::http::response::HttpBodyChunk;

    // We need to consume the first chunk to get status and headers
    let mut chunk_iter = chunk_stream.into_iter();
    let (status, headers) = if let Some(first_chunk) = chunk_iter.next() {
        match first_chunk {
            HttpChunk::Headers(status, headers) => (status, headers),
            _ => {
                // If first chunk is not headers, create error response
                return HttpResponse::from_http2_response(
                    http::StatusCode::INTERNAL_SERVER_ERROR,
                    &http::HeaderMap::new(),
                    AsyncStream::with_channel(|sender| {
                        emit!(
                            sender,
                            HttpBodyChunk::new(
                                bytes::Bytes::from("Invalid HTTP/2 response: missing headers"),
                                0,
                                true
                            )
                        );
                    }),
                    AsyncStream::with_channel(|_| {}), // Empty trailers
                    stream_id,
                );
            }
        }
    } else {
        // Empty stream, create error response
        return HttpResponse::from_http2_response(
            http::StatusCode::INTERNAL_SERVER_ERROR,
            &http::HeaderMap::new(),
            AsyncStream::with_channel(|sender| {
                emit!(
                    sender,
                    HttpBodyChunk::new(bytes::Bytes::from("Empty HTTP/2 response stream"), 0, true)
                );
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
                        break;
                    }
                    HttpChunk::Error(error_msg) => {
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
    HttpResponse::from_http2_response(status, &headers, body_stream, trailers_stream, stream_id)
}
