//! HTTP/2 connection management
//!
//! This module provides HTTP/2 connection types and stream management using h2 crate
//! direct polling primitives integrated with ystream streaming patterns.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Poll, Waker};
use std::time::Instant;

use bytes::Bytes;
use crossbeam_utils::Backoff;
use h2;
use http::Request;
use ystream::{AsyncStream, emit};

use super::streaming::H2ConnectionManager;
use crate::prelude::*;
use crate::protocols::{
    core::{HttpVersion, TimeoutConfig},
    strategy::H2Config,
};
// quiche import removed - not used

static CONNECTION_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Create a thread-safe noop waker for use in `AsyncStream` contexts
fn create_thread_safe_noop_waker() -> Waker {
    futures::task::noop_waker()
}

/// HTTP/2 connection wrapper using direct polling primitives
pub struct H2Connection {
    manager: super::streaming::H2ConnectionManager,
    config: super::super::core::TimeoutConfig,
    h2_config: super::super::strategy::H2Config,
    established_at: Option<Instant>,
    connection_id: u64,
    method: http::Method,
}

impl std::fmt::Debug for H2Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H2Connection")
            .field("manager", &self.manager)
            .field("config", &self.config)
            .field("h2_config", &self.h2_config)
            .field("established_at", &self.established_at)
            .field("connection_id", &self.connection_id)
            .field("method", &self.method)
            .finish()
    }
}

impl Default for H2Connection {
    fn default() -> Self {
        Self::new(http::Method::GET)
    }
}

impl H2Connection {
    #[must_use]
    pub fn new(method: http::Method) -> Self {
        Self::with_config(H2Config::default(), method)
    }

    pub fn with_config(config: H2Config, method: http::Method) -> Self {
        let connection_id = CONNECTION_COUNTER.fetch_add(1, Ordering::Relaxed);

        Self {
            manager: H2ConnectionManager::new(),
            config: TimeoutConfig::default(),
            h2_config: config,
            established_at: Some(Instant::now()),
            connection_id,
            method,
        }
    }

    /// Get the HTTP version
    pub fn version(&self) -> HttpVersion {
        HttpVersion::Http2
    }

    /// Get the timeout configuration
    pub fn config(&self) -> &TimeoutConfig {
        &self.config
    }

    /// Check if the connection is ready to send requests
    #[must_use]
    pub fn is_ready(&self) -> bool {
        !self.manager.is_error()
    }

    /// Send data through HTTP/2 connection
    pub fn send_data(
        &self,
        data: Vec<u8>,
    ) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            // Convert data to H2 frame and emit
            let frame = crate::protocols::frames::H2Frame::Data {
                stream_id: 1,
                data,
                end_stream: false,
            };
            emit!(
                sender,
                crate::protocols::frames::FrameChunk::h2_frame(frame)
            );
        })
    }

    /// Receive data from HTTP/2 connection
    pub fn receive_data(&self) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            // Poll for incoming H2 frames
            let frame = crate::protocols::frames::H2Frame::Data {
                stream_id: 1,
                data: vec![],
                end_stream: false,
            };
            emit!(
                sender,
                crate::protocols::frames::FrameChunk::h2_frame(frame)
            );
        })
    }

    /// Close HTTP/2 connection
    pub fn close(&self) -> AsyncStream<crate::protocols::frames::FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let frame = crate::protocols::frames::H2Frame::GoAway {
                last_stream_id: 0,
                error_code: 0,
                debug_data: vec![],
            };
            emit!(
                sender,
                crate::protocols::frames::FrameChunk::h2_frame(frame)
            );
        })
    }

    /// Send an HTTP/2 request and return a stream of response chunks
    pub fn send_request_stream<T>(
        &self,
        io: T,
        request: Request<()>,
        body: Option<Bytes>,
    ) -> AsyncStream<HttpChunk, 1024>
    where
        T: std::io::Read
            + std::io::Write
            + tokio::io::AsyncRead
            + tokio::io::AsyncWrite
            + Unpin
            + Send
            + 'static,
    {
        let method = self.method.clone();
        let connection_id = self.connection_id;
        AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            let processor = H2RequestProcessor::new(sender, method, connection_id);
            processor.process_request(io, request, body);
        })
    }
}

struct H2RequestProcessor {
    sender: ystream::AsyncStreamSender<HttpChunk, 1024>,
    method: http::Method,
    connection_id: u64,
}

impl H2RequestProcessor {
    fn new(sender: ystream::AsyncStreamSender<HttpChunk, 1024>, method: http::Method, connection_id: u64) -> Self {
        Self { sender, method, connection_id }
    }

    fn process_request<T>(self, io: T, request: Request<()>, body: Option<Bytes>)
    where
        T: std::io::Read
            + std::io::Write
            + tokio::io::AsyncRead
            + tokio::io::AsyncWrite
            + Unpin
            + Send
            + 'static,
    {
        // Elite polling backoff setup - same as ystream pattern
        let waker = create_thread_safe_noop_waker();
        let mut cx = std::task::Context::from_waker(&waker);
        let backoff = Backoff::new();

        // Non-blocking handshake with elite polling
        let mut handshake = Box::pin(
            h2::client::Builder::new()
                .max_frame_size(16_777_215) // Maximum allowed by HTTP/2 spec (2^24 - 1)
                .initial_window_size(65_535 * 1024) // 64MB window for better throughput
                .enable_push(false) // Disable server push to avoid frame parsing issues
                .handshake(io)
        );

        loop {
            match handshake.as_mut().poll(&mut cx) {
                Poll::Ready(Ok((mut send_request, mut connection))) => {
                    // Elite polling for send readiness
                    if let Err(e) =
                        self.wait_for_send_readiness(&mut send_request, &mut cx, &backoff)
                    {
                        let _ = self.sender.try_send(HttpChunk::Error(e));
                        return;
                    }

                    // Send HTTP request
                    match send_request.send_request(request, body.is_none()) {
                        Ok((response_future, mut request_stream)) => {
                            // Send body with elite polling
                            if let Err(e) = self.send_request_body(body, &mut request_stream) {
                                let _ = self.sender.try_send(HttpChunk::Error(e));
                                return;
                            }

                            // Process response with elite polling
                            self.process_response(response_future, &mut cx, &backoff);

                            // Monitor connection with elite polling backoff
                            let connection_backoff = Backoff::new();
                            loop {
                                let pinned_conn = Pin::new(&mut connection);
                                match Future::poll(pinned_conn, &mut cx) {
                                    Poll::Ready(Ok(())) => break, // Connection done
                                    Poll::Ready(Err(e)) => {
                                        let _ = self.sender.try_send(HttpChunk::Error(format!(
                                            "Connection error: {e}"
                                        )));
                                        break;
                                    }
                                    Poll::Pending => {
                                        // ELITE BACKOFF: Same pattern as ystream
                                        connection_backoff.snooze();
                                    }
                                }
                            }
                            break;
                        }
                        Err(e) => {
                            let _ = self
                                .sender
                                .try_send(HttpChunk::Error(format!("Send request error: {e}")));
                            break;
                        }
                    }
                }
                Poll::Ready(Err(e)) => {
                    let _ = self
                        .sender
                        .try_send(HttpChunk::Error(format!("Handshake failed: {e}")));
                    break;
                }
                Poll::Pending => {
                    // ELITE BACKOFF: Progressive waiting like ystream
                    backoff.snooze();
                }
            }
        }
    }

    fn wait_for_send_readiness(
        &self,
        send_request: &mut h2::client::SendRequest<Bytes>,
        cx: &mut std::task::Context,
        backoff: &Backoff,
    ) -> Result<(), String> {
        loop {
            match send_request.poll_ready(cx) {
                Poll::Ready(Ok(())) => break,
                Poll::Ready(Err(e)) => {
                    let error_msg = format!("Send readiness error: {e}");
                    if self
                        .sender
                        .try_send(HttpChunk::Error(error_msg.clone()))
                        .is_err()
                    {
                        return Err(error_msg);
                    }
                    return Err(error_msg);
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
        Ok(())
    }

    fn send_request_body(
        &self,
        body: Option<Bytes>,
        request_stream: &mut h2::SendStream<Bytes>,
    ) -> Result<(), String> {
        if let Some(body_data) = body
            && let Err(e) = request_stream.send_data(body_data, true)
        {
            let error_msg = format!("Send body error: {e}");
            if self
                .sender
                .try_send(HttpChunk::Error(error_msg.clone()))
                .is_err()
            {
                return Err(error_msg);
            }
            return Err(error_msg);
        }
        Ok(())
    }

    fn process_response(
        &self,
        mut response_future: h2::client::ResponseFuture,
        cx: &mut std::task::Context,
        backoff: &Backoff,
    ) {
        loop {
            let pinned_future = Pin::new(&mut response_future);
            match Future::poll(pinned_future, cx) {
                Poll::Ready(Ok(response)) => {
                    self.emit_headers(&response);
                    
                    // Process the body stream for all methods, but handle HEAD differently
                    if self.method == http::Method::HEAD {
                        tracing::debug!(
                            "H2 connection {}: HEAD request - processing empty body stream",
                            self.connection_id
                        );
                        // For HEAD requests, we still need to process the body stream
                        // to properly handle HTTP/2 stream closure, but we don't emit body data
                        self.process_head_body_stream(response.into_body(), cx, backoff);
                    } else {
                        // For all other methods, process the body normally
                        self.process_body_stream(response.into_body(), cx, backoff);
                    }
                    break;
                }
                Poll::Ready(Err(e)) => {
                    let _ = self
                        .sender
                        .try_send(HttpChunk::Error(format!("Response error: {e}")));
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    fn emit_headers(&self, response: &http::Response<h2::RecvStream>) {
        let status = response.status();
        let headers = response.headers().clone();
        let _ = self.sender.try_send(HttpChunk::Headers(status, headers));
    }

    fn process_body_stream(
        &self,
        mut body_stream: h2::RecvStream,
        cx: &mut std::task::Context,
        backoff: &Backoff,
    ) {
        loop {
            match body_stream.poll_data(cx) {
                Poll::Ready(Some(Ok(data))) => {
                    let data_len = data.len();
                    let _ = self.sender.try_send(HttpChunk::Data(data));
                    let _ = body_stream.flow_control().release_capacity(data_len);
                }
                Poll::Ready(Some(Err(e))) => {
                    let _ = self
                        .sender
                        .try_send(HttpChunk::Error(format!("Body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => {
                    // End of body stream, check for trailers
                    self.process_trailers(body_stream, cx, backoff);
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    fn process_trailers(
        &self,
        mut body_stream: h2::RecvStream,
        cx: &mut std::task::Context,
        backoff: &Backoff,
    ) {
        loop {
            match body_stream.poll_trailers(cx) {
                Poll::Ready(Ok(Some(trailers))) => {
                    let _ = self.sender.try_send(HttpChunk::Trailers(trailers));
                    break;
                }
                Poll::Ready(Ok(None)) => {
                    break;
                }
                Poll::Ready(Err(e)) => {
                    let _ = self
                        .sender
                        .try_send(HttpChunk::Error(format!("Trailers error: {e}")));
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }

    fn process_head_body_stream(
        &self,
        mut body_stream: h2::RecvStream,
        cx: &mut std::task::Context,
        backoff: &Backoff,
    ) {
        // For HEAD requests, we must still poll for data frames (which should be empty)
        // to properly consume the stream and prevent "bytes remaining on stream" error
        tracing::debug!(
            "H2 connection {}: HEAD request - polling for empty data frames",
            self.connection_id
        );
        
        loop {
            match body_stream.poll_data(cx) {
                Poll::Ready(Some(Ok(data))) => {
                    let data_len = data.len();
                    // For HEAD requests, data should be empty, but we still need to consume it
                    let _ = body_stream.flow_control().release_capacity(data_len);
                    tracing::debug!(
                        "H2 connection {}: HEAD request received {} bytes (should be 0)",
                        self.connection_id, data_len
                    );
                    // Don't emit data for HEAD requests, just consume it
                }
                Poll::Ready(Some(Err(e))) => {
                    let _ = self
                        .sender
                        .try_send(HttpChunk::Error(format!("HEAD body stream error: {e}")));
                    break;
                }
                Poll::Ready(None) => {
                    // End of body stream, now check for trailers
                    tracing::debug!(
                        "H2 connection {}: HEAD request body stream ended, checking trailers",
                        self.connection_id
                    );
                    self.process_trailers(body_stream, cx, backoff);
                    let _ = self.sender.try_send(HttpChunk::End);
                    break;
                }
                Poll::Pending => {
                    backoff.snooze();
                }
            }
        }
    }
}

impl H2Connection {
    /// Check if the connection has encountered an error
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.manager.is_error()
    }

    pub fn connection_id(&self) -> u64 {
        self.connection_id
    }

    #[must_use]
    pub fn is_established(&self) -> bool {
        self.established_at.is_some()
    }
}

/// HTTP/2 stream wrapper that bridges `h2::RecvStream` to `AsyncStream`
pub struct H2Stream {
    stream: AsyncStream<HttpChunk, 1024>,
}

impl H2Stream {
    /// Create a new `H2Stream` from `h2::RecvStream` using pure streams architecture
    ///
    /// Note: This method currently delegates to an empty stream as recv-only streams
    /// are not the primary use case for this HTTP client library. The main pattern
    /// is request-response via `send_request_stream()`.
    #[must_use]
    pub fn from_recv_stream(_recv_stream: h2::RecvStream) -> Self {
        // Create an empty stream for recv-only scenario
        // Most HTTP client usage goes through send_request_stream() which handles the full lifecycle
        let stream = AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            // Emit end immediately for recv-only streams
            // Real HTTP client usage should use send_request_stream() instead
            emit!(sender, HttpChunk::End);
        });

        Self { stream }
    }

    /// Get the underlying `AsyncStream`
    #[must_use]
    pub fn into_stream(self) -> AsyncStream<HttpChunk, 1024> {
        self.stream
    }

    /// Collect all chunks from the stream
    #[must_use]
    pub fn collect(self) -> Vec<HttpChunk> {
        self.stream.collect()
    }
}

impl ystream::prelude::MessageChunk for H2Connection {
    fn bad_chunk(_error: String) -> Self {
        // Create error connection without tokio dependencies
        Self {
            manager: H2ConnectionManager::new(),
            config: TimeoutConfig::default(),
            h2_config: H2Config::default(),
            established_at: None, // No establishment time for error connections
            connection_id: CONNECTION_COUNTER.fetch_add(1, Ordering::Relaxed),
            method: http::Method::GET, // Default method for error connections
        }
    }

    fn error(&self) -> Option<&str> {
        if self.is_error() {
            Some("H2 connection error")
        } else {
            None
        }
    }
}

impl Clone for H2Connection {
    fn clone(&self) -> Self {
        Self {
            manager: self.manager.clone(),
            config: self.config.clone(),
            h2_config: self.h2_config.clone(),
            established_at: self.established_at,
            connection_id: self.connection_id,
            method: self.method.clone(),
        }
    }
}
