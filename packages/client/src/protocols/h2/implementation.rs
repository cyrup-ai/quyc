//! Direct H2 protocol implementation using ystream `AsyncStream`
//!
//! NO middleware, NO Futures - pure streaming from H2 to `AsyncStream`

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use crossbeam_utils::Backoff;
use http::{HeaderMap, Method, Uri};
use ystream::prelude::MessageChunk;
use ystream::{AsyncStream, emit, spawn_task};

/// H2 response chunk for streaming
#[derive(Debug, Clone, Default)]
pub struct H2Chunk {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    pub stream_id: Option<u32>,
    pub is_complete: bool,
    pub error_message: Option<String>,
}

impl MessageChunk for H2Chunk {
    fn bad_chunk(error: String) -> Self {
        Self {
            status: 500,
            headers: HashMap::new(),
            body: Vec::new(),
            stream_id: None,
            is_complete: true,
            error_message: Some(error),
        }
    }

    fn is_error(&self) -> bool {
        self.error_message.is_some() || self.status >= 400
    }

    fn error(&self) -> Option<&str> {
        self.error_message.as_deref()
    }
}

/// Direct H2 request execution using cooperative processing
pub fn execute_h2_request(
    uri: Uri,
    method: Method,
    headers: HeaderMap,
    body: Vec<u8>,
) -> AsyncStream<H2Chunk, 1024> {
    AsyncStream::with_channel(move |sender| {
        spawn_task(move || {
            let host = uri.host().unwrap_or("localhost");
            let port = uri.port_u16().unwrap_or(80);

            // Elite polling backoff setup - same as H2 connection.rs pattern
            let waker = futures::task::noop_waker();
            let mut cx = Context::from_waker(&waker);
            let backoff = Backoff::new();

            // Create TCP connection cooperatively
            match std::net::TcpStream::connect(format!("{host}:{port}")) {
                Ok(tcp_stream) => {
                    // Convert to tokio::net::TcpStream for H2 compatibility
                    match tokio::net::TcpStream::from_std(tcp_stream) {
                        Ok(tokio_tcp) => {
                            let request_params = H2RequestParams {
                                method,
                                uri,
                                headers,
                                body,
                            };
                            H2Chunk::process_h2_connection_cooperative(
                                &sender,
                                tokio_tcp,
                                request_params,
                                &mut cx,
                                &backoff,
                            );
                        }
                        Err(e) => {
                            emit!(
                                sender,
                                H2Chunk::bad_chunk(format!("TcpStream conversion failed: {e}"))
                            );
                        }
                    }
                }
                Err(e) => {
                    emit!(
                        sender,
                        H2Chunk::bad_chunk(format!("TCP connection failed: {e}"))
                    );
                }
            }
        });
    })
}

/// HTTP request parameters for H2 connection processing
struct H2RequestParams {
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl H2Chunk {
    /// Process H2 connection using cooperative polling patterns
    fn process_h2_connection_cooperative(
        sender: &ystream::AsyncStreamSender<H2Chunk, 1024>,
        tcp_stream: tokio::net::TcpStream,
        request_params: H2RequestParams,
        cx: &mut Context,
        backoff: &Backoff,
    ) {
        // Perform H2 handshake with elite polling
        let mut handshake_future = Box::pin(h2::client::handshake(tcp_stream));

        let (h2_client, connection) = loop {
            match handshake_future.as_mut().poll(cx) {
                Poll::Ready(Ok((client, conn))) => break (client, conn),
                Poll::Ready(Err(e)) => {
                    emit!(
                        sender,
                        H2Chunk::bad_chunk(format!("H2 handshake failed: {e}"))
                    );
                    return;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        };

        // Spawn connection monitoring task
        spawn_task(move || {
            H2Chunk::monitor_h2_connection(connection);
        });

        // Wait for client ready with elite polling
        let mut ready_future = Box::pin(h2_client.ready());
        let mut ready_client = loop {
            match ready_future.as_mut().poll(cx) {
                Poll::Ready(Ok(client)) => break client,
                Poll::Ready(Err(e)) => {
                    emit!(sender, H2Chunk::bad_chunk(format!("H2 ready error: {e}")));
                    return;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        };

        // Build HTTP request
        let http_request = match http::Request::builder()
            .method(request_params.method)
            .uri(request_params.uri)
            .body(())
        {
            Ok(mut req) => {
                *req.headers_mut() = request_params.headers;
                req
            }
            Err(e) => {
                emit!(
                    sender,
                    H2Chunk::bad_chunk(format!("Failed to build HTTP request: {e}"))
                );
                return;
            }
        };

        // Send request
        let (response_future, mut request_stream) =
            match ready_client.send_request(http_request, request_params.body.is_empty()) {
                Ok((resp_future, stream)) => (resp_future, stream),
                Err(e) => {
                    emit!(
                        sender,
                        H2Chunk::bad_chunk(format!("H2 send request error: {e}"))
                    );
                    return;
                }
            };

        // Send request body if present
        if request_params.body.is_empty() {
            if let Err(e) = request_stream.send_data(bytes::Bytes::new(), true) {
                emit!(
                    sender,
                    H2Chunk::bad_chunk(format!("Send empty body error: {e}"))
                );
                return;
            }
        } else if let Err(e) = request_stream.send_data(request_params.body.into(), true) {
            emit!(sender, H2Chunk::bad_chunk(format!("Send body error: {e}")));
            return;
        }

        // Process response with elite polling
        Self::process_h2_response_cooperative(sender, response_future, cx, backoff);
    }

    /// Monitor H2 connection cooperatively
    fn monitor_h2_connection(mut connection: h2::client::Connection<tokio::net::TcpStream>) {
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let backoff = Backoff::new();

        loop {
            let pinned_conn = Pin::new(&mut connection);
            match Future::poll(pinned_conn, &mut cx) {
                Poll::Ready(Ok(()) | Err(_)) => break, // Connection completed normally or error
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    /// Process H2 response using cooperative polling
    fn process_h2_response_cooperative(
        sender: &ystream::AsyncStreamSender<H2Chunk, 1024>,
        mut response_future: h2::client::ResponseFuture,
        cx: &mut Context,
        backoff: &Backoff,
    ) {
        // Poll response future cooperatively
        let response = loop {
            match Pin::new(&mut response_future).poll(cx) {
                Poll::Ready(Ok(resp)) => break resp,
                Poll::Ready(Err(e)) => {
                    emit!(
                        sender,
                        H2Chunk::bad_chunk(format!("H2 response error: {e}"))
                    );
                    return;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        };

        // Extract response data
        let status = response.status().as_u16();
        let headers = Self::convert_headers_to_map(response.headers());

        // Process response body stream
        let mut body_stream = response.into_body();
        let mut body_data = Vec::new();

        loop {
            match body_stream.poll_data(cx) {
                Poll::Ready(Some(Ok(chunk))) => {
                    body_data.extend_from_slice(&chunk);
                    // Release flow control capacity
                    let _ = body_stream.flow_control().release_capacity(chunk.len());
                }
                Poll::Ready(Some(Err(e))) => {
                    emit!(
                        sender,
                        H2Chunk::bad_chunk(format!("Body stream error: {e}"))
                    );
                    return;
                }
                Poll::Ready(None) => {
                    // Stream ended, process trailers
                    Self::process_h2_trailers_cooperative(sender, &mut body_stream, cx, backoff);
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }

        // Emit final response chunk
        let chunk = H2Chunk {
            status,
            headers,
            body: body_data,
            stream_id: None,
            is_complete: true,
            error_message: None,
        };
        emit!(sender, chunk);
    }

    /// Process H2 response trailers cooperatively
    fn process_h2_trailers_cooperative(
        sender: &ystream::AsyncStreamSender<H2Chunk, 1024>,
        body_stream: &mut h2::RecvStream,
        cx: &mut Context,
        backoff: &Backoff,
    ) {
        loop {
            match body_stream.poll_trailers(cx) {
                Poll::Ready(Ok(Some(_trailers))) => {
                    // Could emit trailers as separate chunk if needed
                    break;
                }
                Poll::Ready(Ok(None)) => break, // No trailers
                Poll::Ready(Err(e)) => {
                    emit!(sender, H2Chunk::bad_chunk(format!("Trailers error: {e}")));
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    /// Convert HTTP headers to `HashMap`
    fn convert_headers_to_map(headers: &http::HeaderMap) -> HashMap<String, String> {
        let mut header_map = HashMap::new();
        for (name, value) in headers {
            if let Ok(value_str) = value.to_str() {
                header_map.insert(name.to_string(), value_str.to_string());
            }
        }
        header_map
    }
}
