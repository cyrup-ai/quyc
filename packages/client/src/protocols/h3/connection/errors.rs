//! HTTP/3 connection error types and conversions
//!
//! This module defines error types specific to HTTP/3 operations and provides
//! conversions between quiche errors and quyc error types.

/// HTTP/3 specific errors
#[derive(Debug, thiserror::Error)]
pub enum H3Error {
    #[error("QUIC configuration error: {0}")]
    Configuration(String),
    #[error("QUIC connection error: {0}")]
    Connection(String), 
    #[error("HTTP/3 protocol error: {0}")]
    Protocol(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Timeout error: {0}")]
    Timeout(String),
    #[error("Internal error: {0}")]
    Internal(String),
    #[error("QUIC configuration completely unavailable: {0}")]
    QuicConfigUnavailable(String),
    #[error("QUIC subsystem completely broken: {0}")]
    QuicSubsystemFailure(String),
    #[error("QUIC library initialization failed: {0}")]
    QuicInitializationFailure(String),
}

impl From<quiche::Error> for H3Error {
    fn from(err: quiche::Error) -> Self {
        match err {
            quiche::Error::InvalidFrame | quiche::Error::InvalidStreamState(_) | 
            quiche::Error::InvalidTransportParam => Self::Protocol(err.to_string()),
            quiche::Error::FlowControl | quiche::Error::StreamLimit => Self::Connection(err.to_string()),
            _ => Self::Internal(err.to_string()),
        }
    }
}

impl From<H3Error> for crate::error::HttpError {
    fn from(err: H3Error) -> Self {
        match err {
            H3Error::Network(msg) => crate::error::HttpError::new(crate::error::Kind::Connect).with(msg),
            H3Error::Timeout(msg) => crate::error::HttpError::new(crate::error::Kind::Timeout).with(msg),
            H3Error::Configuration(msg) => crate::error::HttpError::new(crate::error::Kind::Builder).with(msg),
            H3Error::Internal(msg) => crate::error::HttpError::new(crate::error::Kind::Stream).with(msg),
            H3Error::QuicConfigUnavailable(msg) => crate::error::HttpError::new(crate::error::Kind::Builder).with(msg),
            H3Error::QuicSubsystemFailure(msg) => crate::error::HttpError::new(crate::error::Kind::Connect).with(msg),
            H3Error::QuicInitializationFailure(msg) => crate::error::HttpError::new(crate::error::Kind::Builder).with(msg),
            _ => crate::error::HttpError::new(crate::error::Kind::Request).with(err.to_string()),
        }
    }
}