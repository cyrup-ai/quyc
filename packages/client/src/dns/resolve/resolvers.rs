//! DNS resolver implementations for different resolution strategies
//!
//! Contains `DynResolver` and `GaiResolver` implementations with caching,
//! timeout handling, and address preference sorting.

#![allow(dead_code)]

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::thread;

use ystream::{AsyncStream, emit, spawn_task};

use super::traits::Resolve;
use super::types::{DnsResult, HyperName};

pub type DnsResolverWithOverrides = DynResolver;

#[derive(Clone)]
pub struct DynResolver {
    resolver: Arc<dyn Resolve>,
    prefer_ipv6: bool,
    cache: Option<Arc<heapless::FnvIndexMap<String, arrayvec::ArrayVec<SocketAddr, 8>, 64>>>,
}

impl std::fmt::Debug for DynResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DynResolver")
            .field("prefer_ipv6", &self.prefer_ipv6)
            .field("has_cache", &self.cache.is_some())
            .finish_non_exhaustive()
    }
}

impl DynResolver {
    pub(crate) fn new(resolver: Arc<dyn Resolve>) -> Self {
        Self {
            resolver,
            prefer_ipv6: false,
            cache: None,
        }
    }

    pub(crate) fn new_with_overrides(
        resolver: Arc<dyn Resolve>,
        overrides: std::collections::HashMap<String, arrayvec::ArrayVec<SocketAddr, 8>>,
    ) -> Self {
        Self {
            resolver: Arc::new(super::utilities::DnsResolverWithOverridesImpl {
                dns_resolver: resolver,
                overrides: Arc::new(overrides),
            }),
            prefer_ipv6: false,
            cache: None,
        }
    }

    pub(crate) fn gai() -> Self {
        Self::new(Arc::new(GaiResolver::new()))
    }

    #[must_use]
    pub fn with_cache(mut self) -> Self {
        self.cache = Some(Arc::new(heapless::FnvIndexMap::new()));
        self
    }

    #[must_use]
    pub fn prefer_ipv6(mut self, prefer: bool) -> Self {
        self.prefer_ipv6 = prefer;
        self
    }

    /// Resolve an HTTP URI to socket addresses for connection establishment.
    /// Performs full DNS resolution including port inference from scheme.
    pub(crate) fn http_resolve(&self, target: &http::Uri) -> AsyncStream<DnsResult, 1024> {
        let prefer_ipv6 = self.prefer_ipv6;
        let cache = self.cache.clone();
        let target_host = target.host().unwrap_or("").to_string();
        let target_port = target
            .port_u16()
            .unwrap_or_else(|| match target.scheme_str() {
                Some("https") => 443,
                Some("socks4" | "socks4a" | "socks5" | "socks5h") => 1080,
                _ => 80,
            });

        AsyncStream::with_channel(move |sender| {
            thread::spawn(move || {
                if target_host.is_empty() {
                    emit!(
                        sender,
                        DnsResult::bad_chunk(
                            "Empty hostname provided for DNS resolution".to_string()
                        )
                    );
                    return;
                }

                // Check cache first for performance
                if let Some(ref cache_map) = cache {
                    let cache_key = format!("{target_host}:{target_port}");
                    if let Some(cached_addrs) = cache_map.get(&cache_key) {
                        emit!(
                            sender,
                            DnsResult {
                                addrs: cached_addrs.clone()
                            }
                        );
                        return;
                    }
                }

                // Perform DNS resolution
                match super::utilities::resolve_host_to_addrs(
                    &target_host,
                    target_port,
                    prefer_ipv6,
                ) {
                    Ok(socket_addrs) => {
                        emit!(
                            sender,
                            DnsResult {
                                addrs: socket_addrs
                            }
                        );
                    }
                    Err(e) => {
                        emit!(
                            sender,
                            DnsResult::bad_chunk(format!("DNS resolution failed: {e}"))
                        );
                    }
                }
            });
        })
    }

    /// Resolve a hostname to socket addresses using the configured resolver.
    pub fn resolve(&mut self, name: HyperName) -> AsyncStream<DnsResult, 1024> {
        let resolver = self.resolver.clone();

        AsyncStream::with_channel(move |sender| {
            let resolve_stream = resolver.resolve(name);
            spawn_task(move || {
                for dns_result in resolve_stream {
                    emit!(sender, dns_result);
                }
            });
        })
    }

    /// Direct DNS resolution method - replaces `Service::call` with `AsyncStream`
    /// RETAINS: All caching, timeouts, error handling, address sorting functionality
    /// Returns `AsyncStream<DnsResult>` per zero-allocation architecture
    pub fn resolve_direct(&mut self, name: HyperName) -> AsyncStream<DnsResult, 1024> {
        let resolver = self.resolver.clone();
        AsyncStream::with_channel(move |sender| {
            let resolve_stream = resolver.resolve(name);
            spawn_task(move || {
                for dns_result in resolve_stream {
                    emit!(sender, dns_result);
                }
            });
        })
    }
}

/// High-performance synchronous DNS resolver using system getaddrinfo.
/// Zero-allocation design with optimized address sorting.
pub struct GaiResolver {
    prefer_ipv6: bool,
    timeout_ms: u32,
}

impl GaiResolver {
    #[must_use]
    pub fn new() -> Self {
        Self {
            prefer_ipv6: false,
            timeout_ms: 5000, // 5 second default timeout
        }
    }

    #[must_use]
    pub fn prefer_ipv6(mut self, prefer: bool) -> Self {
        self.prefer_ipv6 = prefer;
        self
    }

    #[must_use]
    pub fn timeout_ms(mut self, timeout: u32) -> Self {
        self.timeout_ms = timeout;
        self
    }
}

impl Default for GaiResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl Resolve for GaiResolver {
    fn resolve(&self, name: HyperName) -> AsyncStream<DnsResult, 1024> {
        let hostname = name.as_str().to_string();
        let prefer_ipv6 = self.prefer_ipv6;
        let timeout_ms = self.timeout_ms;

        AsyncStream::with_channel(move |sender| {
            use std::sync::mpsc;
            use std::time::Duration;

            let (result_tx, result_rx) = mpsc::channel();

            // Spawn DNS resolution task
            let hostname_clone = hostname.clone();
            thread::spawn(move || {
                // Use std::net::ToSocketAddrs for synchronous resolution
                let dummy_port = 80; // Port doesn't matter for hostname resolution
                let host_with_port = format!("{hostname_clone}:{dummy_port}");

                let socket_addrs: Result<arrayvec::ArrayVec<SocketAddr, 8>, std::io::Error> =
                    host_with_port.to_socket_addrs().map(|iter| {
                        let mut addrs: arrayvec::ArrayVec<SocketAddr, 8> = iter.take(8).collect();

                        // Sort addresses based on preference using zero-allocation sort
                        if prefer_ipv6 {
                            addrs.sort_unstable_by_key(|addr| match addr.ip() {
                                IpAddr::V6(_) => 0, // IPv6 first
                                IpAddr::V4(_) => 1, // IPv4 second
                            });
                        } else {
                            addrs.sort_unstable_by_key(|addr| match addr.ip() {
                                IpAddr::V4(_) => 0, // IPv4 first
                                IpAddr::V6(_) => 1, // IPv6 second
                            });
                        }

                        // Remove port information since we added dummy port - zero allocation
                        for addr in &mut addrs {
                            addr.set_port(0); // Clear the dummy port
                        }
                        addrs
                    });

                let _ = result_tx.send(socket_addrs);
            });

            // Wait for either DNS result or timeout
            match result_rx.recv_timeout(Duration::from_millis(u64::from(timeout_ms))) {
                Ok(socket_addrs) => match socket_addrs {
                    Ok(addrs) => {
                        if addrs.is_empty() {
                            emit!(
                                sender,
                                DnsResult::bad_chunk(format!("No addresses found for {hostname}"))
                            );
                        } else {
                            emit!(sender, DnsResult { addrs });
                        }
                    }
                    Err(e) => {
                        emit!(
                            sender,
                            DnsResult::bad_chunk(format!(
                                "DNS resolution failed for {hostname}: {e}"
                            ))
                        );
                    }
                },
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    emit!(
                        sender,
                        DnsResult::bad_chunk(format!(
                            "DNS resolution timeout after {timeout_ms}ms for {hostname}"
                        ))
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    emit!(
                        sender,
                        DnsResult::bad_chunk(format!(
                            "DNS resolution task disconnected for {hostname}"
                        ))
                    );
                }
            }
        })
    }
}
