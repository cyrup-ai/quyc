//! Synchronous stream wrappers for HTTP/2 protocol
//!
//! Provides AsyncRead/AsyncWrite implementations for `std::net` types using cooperative polling,
//! eliminating tokio runtime dependencies while maintaining compatibility with h2 crate.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::io::{self, Read, Write};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use crossbeam_utils::Backoff;

/// Synchronous TCP stream wrapper that implements AsyncRead/AsyncWrite
/// 
/// Wraps `std::net::TcpStream` and provides async traits using cooperative polling,
/// following the same pattern as HTTP/3 strategy. This eliminates the need for 
/// `tokio::net::TcpStream` and tokio runtime context.
#[derive(Debug)]
pub struct SyncTcpStreamWrapper {
    stream: std::net::TcpStream,
    read_backoff: Backoff,
    write_backoff: Backoff,
}

impl SyncTcpStreamWrapper {
    /// Create new wrapper from `std::net::TcpStream`
    ///
    /// # Errors
    /// Returns `io::Error` if setting the stream to non-blocking mode fails
    pub fn new(stream: std::net::TcpStream) -> io::Result<Self> {
        // Ensure stream is non-blocking for cooperative polling
        stream.set_nonblocking(true)?;
        
        Ok(Self {
            stream,
            read_backoff: Backoff::new(),
            write_backoff: Backoff::new(),
        })
    }
    
    /// Get reference to underlying stream
    pub fn get_ref(&self) -> &std::net::TcpStream {
        &self.stream
    }
    
    /// Get mutable reference to underlying stream
    pub fn get_mut(&mut self) -> &mut std::net::TcpStream {
        &mut self.stream
    }
    
    /// Take ownership of underlying stream
    pub fn into_inner(self) -> std::net::TcpStream {
        self.stream
    }
}

impl AsyncRead for SyncTcpStreamWrapper {
    fn poll_read(
        mut self: Pin<&mut Self>, 
        _cx: &mut Context<'_>, 
        buf: &mut ReadBuf<'_>
    ) -> Poll<io::Result<()>> {
        let slice = buf.initialize_unfilled();
        match self.stream.read(slice) {
            Ok(n) => {
                self.read_backoff.reset();
                buf.advance(n);
                Poll::Ready(Ok(()))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.read_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.read_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
}

impl AsyncWrite for SyncTcpStreamWrapper {
    fn poll_write(
        mut self: Pin<&mut Self>, 
        _cx: &mut Context<'_>, 
        buf: &[u8]
    ) -> Poll<io::Result<usize>> {
        match self.stream.write(buf) {
            Ok(n) => {
                self.write_backoff.reset();
                Poll::Ready(Ok(n))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.write_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.write_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
    
    fn poll_flush(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.stream.flush() {
            Ok(()) => {
                self.write_backoff.reset();
                Poll::Ready(Ok(()))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.write_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.write_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
    
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // For TCP streams, shutdown is the same as flush
        self.poll_flush(cx)
    }
}

impl Unpin for SyncTcpStreamWrapper {}

/// Synchronous TLS stream wrapper that implements AsyncRead/AsyncWrite
///
/// Wraps `rustls::Stream` over `std::net::TcpStream` and provides async traits using 
/// cooperative polling, maintaining consistency with `SyncTcpStreamWrapper`.
#[derive(Debug)]
pub struct SyncTlsStreamWrapper<T> {
    stream: T,
    read_backoff: Backoff,
    write_backoff: Backoff,
}

impl<T> SyncTlsStreamWrapper<T> {
    /// Create new wrapper from any stream type
    pub fn new(stream: T) -> Self {
        Self {
            stream,
            read_backoff: Backoff::new(),
            write_backoff: Backoff::new(),
        }
    }
    
    /// Get reference to underlying stream
    pub fn get_ref(&self) -> &T {
        &self.stream
    }
    
    /// Get mutable reference to underlying stream
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.stream
    }
    
    /// Take ownership of underlying stream
    pub fn into_inner(self) -> T {
        self.stream
    }
}

impl<T> AsyncRead for SyncTlsStreamWrapper<T> 
where 
    T: Read + Unpin
{
    fn poll_read(
        mut self: Pin<&mut Self>, 
        _cx: &mut Context<'_>, 
        buf: &mut ReadBuf<'_>
    ) -> Poll<io::Result<()>> {
        let slice = buf.initialize_unfilled();
        match self.stream.read(slice) {
            Ok(n) => {
                self.read_backoff.reset();
                buf.advance(n);
                Poll::Ready(Ok(()))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.read_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.read_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
}

impl<T> AsyncWrite for SyncTlsStreamWrapper<T> 
where 
    T: Write + Unpin
{
    fn poll_write(
        mut self: Pin<&mut Self>, 
        _cx: &mut Context<'_>, 
        buf: &[u8]
    ) -> Poll<io::Result<usize>> {
        match self.stream.write(buf) {
            Ok(n) => {
                self.write_backoff.reset();
                Poll::Ready(Ok(n))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.write_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.write_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
    
    fn poll_flush(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.stream.flush() {
            Ok(()) => {
                self.write_backoff.reset();
                Poll::Ready(Ok(()))
            },
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Cooperative yield using backoff pattern from HTTP/3
                self.write_backoff.snooze();
                Poll::Pending
            },
            Err(e) => {
                self.write_backoff.reset();
                Poll::Ready(Err(e))
            }
        }
    }
    
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // For most streams, shutdown is the same as flush
        self.poll_flush(cx)
    }
}

impl<T> Unpin for SyncTlsStreamWrapper<T> {}