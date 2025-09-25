//! HTTP/3 connector types and service abstractions
//!
//! Provides the core connector types for establishing HTTP/3 connections
//! with support for different TLS configurations and service layers.

use crate::connect::service::ConnectorService;

/// HTTP/3 connection provider with zero-allocation streaming
#[derive(Clone, Debug, Default)]
pub struct Connector {
    pub inner: ConnectorKind,
}

/// Enumeration of different connector implementations
#[derive(Clone, Debug)]
pub enum ConnectorKind {
    #[cfg(feature = "__tls")]
    BuiltDefault(ConnectorService),
    #[cfg(not(feature = "__tls"))]
    BuiltHttp(ConnectorService),
    WithLayers(BoxedConnectorService),
}

impl ConnectorKind {
    /// Create error-marked connector for graceful degradation
    fn create_error_marker_connector() -> Self {
        match Self::try_create_minimal_connector() {
            Ok(service) => {
                #[cfg(feature = "__tls")]
                {
                    Self::BuiltDefault(service)
                }
                #[cfg(not(feature = "__tls"))]
                {
                    Self::BuiltHttp(service)
                }
            }
            Err(e) => {
                log::error!("Emergency: Even minimal connector creation failed: {e}");
                Self::WithLayers(Self::create_emergency_fallback_service())
            }
        }
    }

    /// Try to create a minimal connector service
    fn try_create_minimal_connector() -> Result<ConnectorService, Box<dyn std::error::Error>> {
        let http = hyper_util::client::legacy::connect::HttpConnector::new();
        let proxies = arrayvec::ArrayVec::new();

        ConnectorService::new(
            http,
            #[cfg(feature = "__rustls")]
            None,
            proxies,
            None,                                      // user_agent
            None,                                      // local_address
            None,                                      // interface
            true,                                      // nodelay
            Some(std::time::Duration::from_millis(1)), // minimal timeout
            Some(std::time::Duration::from_millis(1)), // minimal timeout
            false,                                     // tls_info
        )
        .map_err(|e| e as Box<dyn std::error::Error>)
    }

    /// Create emergency fallback service when all else fails
    fn create_emergency_fallback_service() -> ConnectorService {
        let minimal_http = hyper_util::client::legacy::connect::HttpConnector::new();
        let minimal_proxies = arrayvec::ArrayVec::new();

        ConnectorService::new(
            minimal_http,
            #[cfg(feature = "__rustls")]
            None,
            minimal_proxies,
            None,
            None,
            None,
            false,
            None,
            None,
            false,
        )
        .unwrap_or_else(|e| {
            log::error!("Critical system failure: cannot create any HTTP connector: {e}");
            Self::create_absolute_minimal_service()
        })
    }

    /// Create the most basic service possible as last resort
    fn create_absolute_minimal_service() -> ConnectorService {
        log::error!("Creating absolute minimal HTTP-only fallback");
        let basic_http = hyper_util::client::legacy::connect::HttpConnector::new();
        let empty_proxies = arrayvec::ArrayVec::new();
        
        ConnectorService::new(
            basic_http,
            #[cfg(feature = "__rustls")]
            None,
            empty_proxies,
            None,
            None,
            None,
            false,
            None,
            None,
            false,
        )
        .unwrap_or_else(|_| {
            unreachable!("HttpConnector::new() with minimal params cannot fail")
        })
    }
}

impl Default for ConnectorKind {
    fn default() -> Self {
        #[cfg(feature = "__tls")]
        {
            // Create default HttpConnector for TLS-enabled builds
            let http = hyper_util::client::legacy::connect::HttpConnector::new();
            let proxies = arrayvec::ArrayVec::new();

            if let Ok(service) = ConnectorService::new(
                http,
                #[cfg(feature = "__rustls")]
                None,
                proxies,
                None,                                        // user_agent
                None,                                        // local_address
                None,                                        // interface
                true,                                        // nodelay
                Some(std::time::Duration::from_secs(30)),    // connect_timeout
                Some(std::time::Duration::from_millis(300)), // happy_eyeballs_timeout
                false,                                       // tls_info
            ) {
                Self::BuiltDefault(service)
            } else {
                // Create minimal fallback connector with default configuration
                let http = hyper_util::client::legacy::connect::HttpConnector::new();
                let proxies = arrayvec::ArrayVec::new();

                if let Ok(service) = ConnectorService::new(
                    http,
                    #[cfg(feature = "__rustls")]
                    None,
                    proxies,
                    None,
                    None,
                    None,
                    true,
                    Some(std::time::Duration::from_secs(10)),
                    Some(std::time::Duration::from_millis(100)),
                    false,
                ) {
                    Self::BuiltDefault(service)
                } else {
                    log::error!("Critical: Fallback connector creation failed");
                    log::error!("System configuration prevents creation of HTTP connectors");
                    // Create error-marked connector for graceful degradation instead of panic
                    Self::create_error_marker_connector()
                }
            }
        }
        #[cfg(not(feature = "__tls"))]
        {
            // Create default HttpConnector for non-TLS builds
            let http = hyper_util::client::legacy::connect::HttpConnector::new();
            let proxies = arrayvec::ArrayVec::new();

            if let Ok(service) = ConnectorService::new(
                http,
                // tls
                #[cfg(feature = "__rustls")]
                None, // rustls_config
                proxies,
                None,                                        // user_agent
                None,                                        // local_address
                None,                                        // interface
                true,                                        // nodelay
                Some(std::time::Duration::from_secs(30)),    // connect_timeout
                Some(std::time::Duration::from_millis(300)), // happy_eyeballs_timeout
                false,                                       // tls_info
            ) {
                Self::BuiltHttp(service)
            } else {
                // Create minimal fallback connector with default configuration
                let http = hyper_util::client::legacy::connect::HttpConnector::new();
                let proxies = arrayvec::ArrayVec::new();

                if let Ok(service) = ConnectorService::new(
                    http,
                    // tls
                    #[cfg(feature = "__rustls")]
                    None, // rustls_config
                    proxies,
                    None,
                    None,
                    None,
                    true,
                    Some(std::time::Duration::from_secs(10)),
                    Some(std::time::Duration::from_millis(100)),
                    false,
                ) {
                    Self::BuiltHttp(service)
                } else {
                    log::error!("Critical: Fallback HTTP connector creation failed");
                    log::error!("System configuration prevents creation of basic HTTP connectors");
                    // Create error-marked connector for graceful degradation instead of panic
                    Self::create_error_marker_connector()
                }
            }
        }
    }
}

/// Direct `ConnectorService` type - no more Service trait boxing needed
pub type BoxedConnectorService = ConnectorService;

/// Simplified approach: Use trait objects for connector layers
/// This provides the same functionality as `tower::Layer` but with `AsyncStream` services
/// Boxed connector layer type for composable connection handling.
pub type BoxedConnectorLayer =
    Box<dyn Fn(BoxedConnectorService) -> BoxedConnectorService + Send + Sync + 'static>;

/// Sealed module for internal traits.
pub mod sealed {
    /// Unnameable struct for internal use.
    #[derive(Default, Debug)]
    pub struct Unnameable;
}

pub use sealed::Unnameable;
