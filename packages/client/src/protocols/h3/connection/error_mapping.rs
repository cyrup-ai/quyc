//! Error Mapping for HTTP/3
//!
//! Maps `quiche::h3::Error` and `quiche::Error` variants to `crate::error::HttpError`
//! with proper error context preservation and semantic classification.

use crate::error::{HttpError, Kind};
use std::error::Error;

/// Map `quiche::h3::Error` to `HttpError` with context preservation
///
/// Provides semantic error classification for proper error handling,
/// retry logic, and user-facing error messages.
pub fn map_h3_error(error: quiche::h3::Error) -> HttpError {
    match error {
        quiche::h3::Error::Done => {
            // Not actually an error - indicates no more work available
            HttpError::new(Kind::Request).with(std::io::Error::other("Operation would block"))
        }

        quiche::h3::Error::BufferTooShort => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 buffer too short"))
        }

        quiche::h3::Error::InternalError => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 internal error"))
        }

        quiche::h3::Error::ExcessiveLoad => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 excessive load detected")),

        quiche::h3::Error::IdError => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 stream/push ID error"))
        }

        quiche::h3::Error::StreamCreationError => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("HTTP/3 stream creation failed")),

        quiche::h3::Error::ClosedCriticalStream => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("HTTP/3 critical stream closed")),

        quiche::h3::Error::MissingSettings => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 missing SETTINGS frame")),

        quiche::h3::Error::FrameUnexpected => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 unexpected frame received")),

        quiche::h3::Error::FrameError => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 frame format error"))
        }

        quiche::h3::Error::QpackDecompressionFailed => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 QPACK decompression failed")),

        quiche::h3::Error::TransportError(quic_error) => {
            // Delegate to QUIC error mapping
            map_quic_error(quic_error)
        }

        quiche::h3::Error::StreamBlocked => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("HTTP/3 stream blocked"))
        }

        quiche::h3::Error::SettingsError => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 SETTINGS frame error"))
        }

        quiche::h3::Error::RequestRejected => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 request rejected by server")),

        quiche::h3::Error::RequestCancelled => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 request cancelled"))
        }

        quiche::h3::Error::RequestIncomplete => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 request incomplete"))
        }

        quiche::h3::Error::MessageError => {
            HttpError::new(Kind::Request).with(std::io::Error::other("HTTP/3 message format error"))
        }

        quiche::h3::Error::ConnectError => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("HTTP/3 CONNECT method failed")),

        quiche::h3::Error::VersionFallback => HttpError::new(Kind::Request)
            .with(std::io::Error::other("HTTP/3 version fallback required")),
    }
}

/// Map `quiche::Error` (QUIC level) to `HttpError` with context preservation
///
/// Handles transport-level QUIC errors that can occur during connection
/// establishment, data transmission, and connection management.
pub fn map_quic_error(error: quiche::Error) -> HttpError {
    match error {
        quiche::Error::Done => {
            // Not actually an error - indicates no more work available
            HttpError::new(Kind::Request).with(std::io::Error::other("QUIC operation would block"))
        }

        quiche::Error::BufferTooShort => {
            HttpError::new(Kind::Request).with(std::io::Error::other("QUIC buffer too short"))
        }

        quiche::Error::UnknownVersion => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC unknown protocol version")),

        quiche::Error::InvalidFrame => {
            HttpError::new(Kind::Request).with(std::io::Error::other("QUIC invalid frame received"))
        }

        quiche::Error::InvalidPacket => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC invalid packet received")),

        quiche::Error::InvalidState => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC connection in invalid state")),

        quiche::Error::InvalidStreamState(_) => HttpError::new(Kind::Request)
            .with(std::io::Error::other("QUIC stream in invalid state")),

        quiche::Error::InvalidTransportParam => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC invalid transport parameter")),

        quiche::Error::CryptoFail => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC cryptographic operation failed")),

        quiche::Error::TlsFail => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC TLS handshake failed"))
        }

        quiche::Error::FlowControl => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC flow control violation"))
        }

        quiche::Error::StreamLimit => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC stream limit exceeded"))
        }

        quiche::Error::FinalSize => HttpError::new(Kind::Request)
            .with(std::io::Error::other("QUIC stream final size error")),

        quiche::Error::CongestionControl => HttpError::new(Kind::Connect)
            .with(std::io::Error::other("QUIC congestion control error")),

        quiche::Error::IdLimit => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC ID limit exceeded"))
        }

        quiche::Error::OutOfIdentifiers => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC out of identifiers"))
        }

        quiche::Error::KeyUpdate => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC key update failed"))
        }

        quiche::Error::CryptoBufferExceeded => {
            HttpError::new(Kind::Connect).with(std::io::Error::other("QUIC crypto buffer exceeded"))
        }

        quiche::Error::StreamStopped(_) => HttpError::new(Kind::Request)
            .with(std::io::Error::other("QUIC stream was stopped by peer")),

        quiche::Error::StreamReset(_) => HttpError::new(Kind::Request)
            .with(std::io::Error::other("QUIC stream was reset by peer")),

        quiche::Error::InvalidAckRange => {
            HttpError::new(Kind::Request).with(std::io::Error::other("QUIC invalid ACK range"))
        }

        quiche::Error::OptimisticAckDetected => HttpError::new(Kind::Request)
            .with(std::io::Error::other("QUIC optimistic ACK detected")),
        // Handle key-related errors - removed KeyDropped as it doesn't exist in current quiche version
        // quiche::Error::KeyDropped => { ... },
    }
}

/// Check if an error is recoverable and should trigger retry logic
///
/// Determines whether the operation should be retried based on the error type.
/// Helps implement intelligent retry policies for transient failures.
#[must_use]
pub fn is_recoverable_error(error: &HttpError) -> bool {
    match &error.inner.kind {
        // Connection and timeout errors may be recoverable with backoff
        Kind::Connect | Kind::Timeout => true,

        // Request errors are usually not recoverable
        Kind::Request => false,

        // Other errors depend on the underlying cause
        _ => {
            // Check if the underlying error suggests recoverability
            if let Some(source) = error.source() {
                // Try to downcast to std::io::Error to check kind
                if let Some(io_error) = source.downcast_ref::<std::io::Error>() {
                    matches!(
                        io_error.kind(),
                        std::io::ErrorKind::ConnectionRefused
                            | std::io::ErrorKind::ConnectionAborted
                            | std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::Interrupted
                    )
                } else {
                    false
                }
            } else {
                false
            }
        }
    }
}

/// Get retry delay for recoverable errors
///
/// Implements exponential backoff with jitter for retry policies.
/// Returns None if the error should not be retried.
#[must_use]
pub fn get_retry_delay(error: &HttpError, attempt: u32) -> Option<std::time::Duration> {
    if !is_recoverable_error(error) {
        return None;
    }

    // Maximum retry attempts
    if attempt >= 3 {
        return None;
    }

    // Base delay starts at 100ms and doubles each attempt
    let base_delay_ms = 100u64 * (1 << attempt);

    // Add jitter (up to 25% variation)
    let jitter_ms = (base_delay_ms / 4).min(100);
    let delay_ms = base_delay_ms + (jitter_ms / 2); // Simplified jitter

    Some(std::time::Duration::from_millis(delay_ms))
}

/// Extract connection-level error codes for QUIC `CONNECTION_CLOSE` frames
///
/// Provides the appropriate error code to send in QUIC `CONNECTION_CLOSE`
/// frames based on the HTTP/3 or QUIC error type.
#[must_use]
pub fn get_connection_close_code(error: &quiche::h3::Error) -> u64 {
    match error {
        quiche::h3::Error::Done => 0x100,                     // H3_NO_ERROR
        quiche::h3::Error::InternalError => 0x102,            // H3_INTERNAL_ERROR
        quiche::h3::Error::StreamCreationError => 0x103,      // H3_STREAM_CREATION_ERROR
        quiche::h3::Error::ClosedCriticalStream => 0x104,     // H3_CLOSED_CRITICAL_STREAM
        quiche::h3::Error::FrameUnexpected => 0x105,          // H3_FRAME_UNEXPECTED
        quiche::h3::Error::FrameError => 0x106,               // H3_FRAME_ERROR
        quiche::h3::Error::ExcessiveLoad => 0x107,            // H3_EXCESSIVE_LOAD
        quiche::h3::Error::IdError => 0x108,                  // H3_ID_ERROR
        quiche::h3::Error::SettingsError => 0x109,            // H3_SETTINGS_ERROR
        quiche::h3::Error::MissingSettings => 0x10a,          // H3_MISSING_SETTINGS
        quiche::h3::Error::RequestRejected => 0x10b,          // H3_REQUEST_REJECTED
        quiche::h3::Error::RequestCancelled => 0x10c,         // H3_REQUEST_CANCELLED
        quiche::h3::Error::RequestIncomplete => 0x10d,        // H3_REQUEST_INCOMPLETE
        quiche::h3::Error::MessageError => 0x10e,             // H3_MESSAGE_ERROR
        quiche::h3::Error::ConnectError => 0x10f,             // H3_CONNECT_ERROR
        quiche::h3::Error::VersionFallback => 0x110,          // H3_VERSION_FALLBACK
        quiche::h3::Error::QpackDecompressionFailed => 0x200, // QPACK_DECOMPRESSION_FAILED

        // Transport errors use QUIC error codes
        quiche::h3::Error::TransportError(_) => 0x01, // INTERNAL_ERROR

        // Catch-all for unmapped errors
        _ => 0x101, // H3_GENERAL_PROTOCOL_ERROR
    }
}

/// Create user-facing error message from `HttpError`
///
/// Provides human-readable error descriptions while preserving
/// technical details for debugging purposes.
#[must_use]
pub fn format_user_error(error: &HttpError) -> String {
    match &error.inner.kind {
        Kind::Connect => {
            "Failed to establish connection to server. The server may be unavailable or there may be network/security issues.".to_string()
        },

        Kind::Timeout => {
            "Request timed out. The server may be slow to respond.".to_string()
        },

        Kind::Request => {
            "Request error occurred. This may be due to protocol issues or server rejection.".to_string()
        },

        Kind::Status(_, _) => {
            "Server returned an error response.".to_string()
        },

        _ => {
            format!("An error occurred: {error}")
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_h3_error_mapping() {
        let h3_error = quiche::h3::Error::StreamCreationError;
        let http_error = map_h3_error(h3_error);

        assert!(matches!(http_error.inner.kind, Kind::Connect));
        assert!(http_error.to_string().contains("stream creation"));
    }

    #[test]
    fn test_quic_error_mapping() {
        let quic_error = quiche::Error::TlsFail;
        let http_error = map_quic_error(quic_error);

        assert!(matches!(http_error.inner.kind, Kind::Connect));
        assert!(http_error.to_string().contains("TLS"));
    }

    #[test]
    fn test_recoverable_errors() {
        let network_error = HttpError::new(Kind::Connect);
        assert!(is_recoverable_error(&network_error));

        let protocol_error = HttpError::new(Kind::Request);
        assert!(!is_recoverable_error(&protocol_error));
    }

    #[test]
    fn test_retry_delay() {
        let network_error = HttpError::new(Kind::Connect);

        // First attempt should have delay
        let delay1 = get_retry_delay(&network_error, 0);
        assert!(delay1.is_some());
        let delay1_value = delay1.expect("First retry attempt should have delay");
        assert!(delay1_value.as_millis() >= 100);

        // Second attempt should have longer delay
        let delay2 = get_retry_delay(&network_error, 1);
        assert!(delay2.is_some());
        let delay2_value = delay2.expect("Second retry attempt should have delay");
        assert!(delay2_value > delay1_value);

        // Too many attempts should return None
        let delay_none = get_retry_delay(&network_error, 5);
        assert!(delay_none.is_none());
    }

    #[test]
    fn test_connection_close_codes() {
        assert_eq!(
            get_connection_close_code(&quiche::h3::Error::StreamCreationError),
            0x103
        );
        assert_eq!(
            get_connection_close_code(&quiche::h3::Error::FrameError),
            0x106
        );
        assert_eq!(get_connection_close_code(&quiche::h3::Error::Done), 0x100);
    }
}
