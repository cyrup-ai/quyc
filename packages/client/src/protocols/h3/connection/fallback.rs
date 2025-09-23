//! HTTP/3 connection fallback and error handling
//!
//! This module provides fallback connection creation logic for when
//! QUIC subsystem fails or is unavailable.

use std::net::SocketAddr;
use std::sync::Arc;

use super::{errors::H3Error, types::H3Connection};
use crate::protocols::core::TimeoutConfig;

impl H3Connection {
    /// Create an error connection when normal connection fails
    ///
    /// # Errors
    /// Returns `H3Error` if:
    /// - QUIC configuration creation fails
    /// - Connection establishment fails
    /// - QUIC subsystem is completely unavailable
    pub fn create_error_connection() -> Result<Self, H3Error> {
        tracing::debug!(
            target: "quyc::protocols::h3",
            "Creating error connection for failed H3 connection attempt"
        );

        let scid = quiche::ConnectionId::from_ref(b"error_conn");
        let addr = SocketAddr::from(([127, 0, 0, 1], 0));

        // Try to create minimal QUIC configuration
        match quiche::Config::new(quiche::PROTOCOL_VERSION) {
            Ok(mut cfg) => {
                // Set minimal configuration
                cfg.set_max_idle_timeout(0);
                cfg.set_initial_max_data(512);
                cfg.set_initial_max_streams_bidi(1);
                cfg.set_initial_max_streams_uni(0);
                
                // Try to set HTTP/3 protocol (not critical if it fails)
                let _ = cfg.set_application_protos(&[b"h3"]);
                
                match quiche::connect(None, &scid, addr, addr, &mut cfg) {
                    Ok(mut conn) => {
                        let _ = conn.close(true, 0x100, b"error_marker");
                        // Create channel for new architecture compatibility
                        let (request_sender, _) = super::request_sender::H3RequestSender::new(1024);
                        
                        Ok(Self {
                            request_sender,
                            config: TimeoutConfig::default(),
                            inner: Arc::new(std::sync::Mutex::new(conn)),
                            h3_conn: Arc::new(std::sync::Mutex::new(None)),
                        })
                    }
                    Err(_) => {
                        // Fallback: Create closed connection using fallback method
                        match Self::create_fallback_error_connection() {
                            Ok(fallback_conn) => Ok(fallback_conn),
                            Err(fallback_err) => {
                                tracing::error!(
                                    target: "quyc::protocols::h3",
                                    error = %fallback_err,
                                    "Failed to create fallback error connection"
                                );
                                // Return a minimal connection using the basic error marker approach
                                Self::create_minimal_error_marker()
                            }
                        }
                    }
                }
            }
            Err(_) => {
                // Complete QUIC failure: Create minimal error marker
                match Self::create_fallback_error_connection() {
                    Ok(fallback_conn) => Ok(fallback_conn),
                    Err(fallback_err) => {
                        tracing::error!(
                            target: "quyc::protocols::h3",
                            error = %fallback_err,
                            "Complete QUIC subsystem failure"
                        );
                        // Last resort: return minimal error marker
                        Self::create_minimal_error_marker()
                    }
                }
            }
        }
    }
    
    /// Try to create a minimal QUIC connection for error marking
    fn try_create_error_connection(scid: &quiche::ConnectionId, addr: std::net::SocketAddr) -> Option<quiche::Connection> {
        // Attempt 1: Basic QUIC config
        if let Ok(mut cfg) = quiche::Config::new(quiche::PROTOCOL_VERSION) {
            let _ = cfg.set_application_protos(&[b"h3"]);
            cfg.set_max_idle_timeout(0); // Immediate timeout = always closed/error state
            
            if let Ok(mut conn) = quiche::connect(None, scid, addr, addr, &mut cfg) {
                let _ = conn.close(true, 0x100, b"error marker");
                return Some(conn);
            }
        }
        
        // Attempt 2: Even more minimal config
        if let Ok(mut cfg) = quiche::Config::new(quiche::PROTOCOL_VERSION) {
            cfg.set_max_idle_timeout(0);
            // Skip application protocol setup if it fails
            if let Ok(mut conn) = quiche::connect(None, scid, addr, addr, &mut cfg) {
                let _ = conn.close(true, 0x100, b"minimal error");
                return Some(conn);
            }
        }
        
        None // QUIC completely unavailable
    }

    /// Create fallback error connection when QUIC subsystem fails
    /// 
    /// This function safely handles QUIC subsystem failures without panicking.
    /// Returns a Result to allow callers to properly handle connection failures.
    fn create_fallback_error_connection() -> Result<Self, H3Error> {
        tracing::debug!(
            target: "quyc::protocols::h3", 
            "Creating fallback error connection for QUIC subsystem failure"
        );
        
        // Strategy 1: Try to create a minimal working connection for error signaling
        let scid = quiche::ConnectionId::from_ref(b"fallback_conn");
        let local_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        
        // Attempt to create basic QUIC configuration
        let mut config = quiche::Config::new(quiche::PROTOCOL_VERSION)
            .map_err(|e| H3Error::Configuration(format!("Failed to create QUIC config: {e}")))?;
        
        // Configure minimal parameters for immediate error state
        config.set_max_idle_timeout(1); // 1ms timeout for immediate failure
        config.set_initial_max_data(1024); // Minimal data allowance
        config.set_initial_max_streams_bidi(1);
        config.set_initial_max_streams_uni(0);
        
        // Set HTTP/3 application protocol
        config.set_application_protos(&[b"h3"])
            .map_err(|e| H3Error::Protocol(format!("Failed to set HTTP/3 protocol: {e}")))?;
        
        // Try to create connection - use unreachable address for immediate failure
        let unreachable_addr = SocketAddr::from(([192, 0, 2, 1], 1)); // RFC 5737 test address
        
        match quiche::connect(None, &scid, local_addr, unreachable_addr, &mut config) {
            Ok(mut connection) => {
                // Close connection immediately to put it in error state
                let close_result = connection.close(true, 0x100, b"Fallback error connection");
                if let Err(e) = close_result {
                    tracing::debug!("Close connection result: {e} (expected for error state)");
                }
                
                tracing::debug!("Successfully created fallback error connection");
                // Create channel for new architecture compatibility
                let (request_sender, _) = super::request_sender::H3RequestSender::new(1024);
                
                Ok(Self {
                    request_sender,
                    config: TimeoutConfig {
                        request_timeout: std::time::Duration::from_millis(1),
                        connect_timeout: std::time::Duration::from_millis(1),
                        idle_timeout: std::time::Duration::from_millis(1),
                        keepalive_timeout: None,
                    },
                    inner: Arc::new(std::sync::Mutex::new(connection)),
                    h3_conn: Arc::new(std::sync::Mutex::new(None)),
                })
            }
            Err(e) => {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    error = %e,
                    "Failed to create fallback QUIC connection - QUIC subsystem unavailable"
                );
                
                // Strategy 2: Try with even more minimal configuration
                let mut minimal_config = quiche::Config::new(quiche::PROTOCOL_VERSION)
                    .map_err(|config_err| H3Error::Configuration(format!("QUIC completely unavailable: {config_err}")))?;
                
                // Use absolute minimal configuration
                minimal_config.set_max_idle_timeout(0); // No timeout
                
                // Try connection without protocol setup
                match quiche::connect(None, &scid, local_addr, local_addr, &mut minimal_config) {
                    Ok(mut minimal_conn) => {
                        let _ = minimal_conn.close(true, 0x100, b"minimal_fallback");
                        
                        tracing::warn!("Created minimal fallback connection without HTTP/3 protocol");
                        // Create channel for new architecture compatibility
                        let (request_sender, _) = super::request_sender::H3RequestSender::new(1024);
                        
                        Ok(Self {
                            request_sender,
                            config: TimeoutConfig::default(),
                            inner: Arc::new(std::sync::Mutex::new(minimal_conn)),
                            h3_conn: Arc::new(std::sync::Mutex::new(None)),
                        })
                    }
                    Err(minimal_err) => {
                        // Complete QUIC failure - return structured error
                        Err(H3Error::Connection(format!(
                            "QUIC subsystem completely unavailable. Primary error: {e}, Minimal config error: {minimal_err}"
                        )))
                    }
                }
            }
        }
    }

    /// Create absolute minimal error marker when all other connection attempts fail
    /// 
    /// This is the last resort when both normal connection creation and fallback fail.
    /// Creates the most basic possible connection for error signaling.
    fn create_minimal_error_marker() -> Result<Self, H3Error> {
        tracing::warn!(
            target: "quyc::protocols::h3",
            "Creating minimal error marker - QUIC subsystem completely unavailable"
        );

        // Create basic QUIC configuration with no fancy options
        let mut basic_config = quiche::Config::new(quiche::PROTOCOL_VERSION)
            .or_else(|_| quiche::Config::new(0x1))  // Try fallback version
            .map_err(|e| H3Error::QuicConfigUnavailable(
                format!("QUIC library completely broken - cannot create basic configuration: {e}")
            ))?;

        // Set absolute minimal parameters
        basic_config.set_max_idle_timeout(0); // No timeout
        basic_config.set_initial_max_data(512); // Absolute minimum
        basic_config.set_initial_max_streams_bidi(0); // No bidirectional streams
        basic_config.set_initial_max_streams_uni(0); // No unidirectional streams

        // Skip application protocol - not essential for error marker

        let error_scid = quiche::ConnectionId::from_ref(b"error_final");
        let error_addr = SocketAddr::from(([127, 0, 0, 1], 1));

        // This should succeed with minimal config, or return error if QUIC is completely broken
        let mut error_conn = quiche::connect(None, &error_scid, error_addr, error_addr, &mut basic_config)
            .map_err(|e| H3Error::QuicSubsystemFailure(
                format!("QUIC library completely broken - cannot create minimal connection: {e}")
            ))?;

        // Close the connection to mark it as error state
        let _ = error_conn.close(true, 0xFF, b"error_marker");

        // Create channel for new architecture compatibility
        let (request_sender, _) = super::request_sender::H3RequestSender::new(1024);

        Ok(Self {
            request_sender,
            config: TimeoutConfig {
                request_timeout: std::time::Duration::from_millis(1),
                connect_timeout: std::time::Duration::from_millis(1),
                idle_timeout: std::time::Duration::from_millis(1),
                keepalive_timeout: None,
            },
            inner: Arc::new(std::sync::Mutex::new(error_conn)),
            h3_conn: Arc::new(std::sync::Mutex::new(None)),
        })
    }
}