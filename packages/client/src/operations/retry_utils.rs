//! Retry utilities for robust network operations
//!
//! Provides zero-allocation retry logic with exponential backoff, jitter,
//! and intelligent error classification for production-quality reliability.

use std::time::Duration;
use http::StatusCode;
use crate::operations::download_config::RetryConfig;

/// Error classification for retry decision making
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClassification {
    /// Error is retryable - network issues, timeouts, server capacity problems
    Retryable,
    /// Error is permanent - authentication, not found, forbidden
    Permanent,
}

/// Network error types that are retryable
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkErrorType {
    /// Connection timeout or refused
    Connection,
    /// DNS resolution failure
    DnsResolution,
    /// Network I/O timeout
    IoTimeout,
    /// SSL/TLS handshake failure
    TlsHandshake,
    /// Generic network error
    Generic,
}

/// Calculate exponential backoff delay with jitter for the next retry attempt
///
/// # Arguments
/// * `config` - Retry configuration containing delay bounds
/// * `current_delay` - Current retry delay (will be doubled)
/// * `attempt` - Current attempt number (for logging/metrics)
///
/// # Returns
/// Duration for next retry delay with exponential backoff and jitter applied
///
/// # Performance
/// Zero-allocation implementation with optimized arithmetic and const operations
#[must_use]
#[inline]
pub fn exponential_backoff_with_jitter(
    config: &RetryConfig,
    current_delay: Duration,
    _attempt: usize, // Reserved for future metrics integration
) -> Duration {
    // Exponential backoff: double the delay
    let next_delay = current_delay.saturating_mul(2);
    
    // Apply maximum delay limit
    let clamped_delay = next_delay.min(config.max_delay);
    
    // Add jitter (0-100ms) to prevent thundering herd
    let jitter_ms = fastrand::u64(0..=100);
    let jitter = Duration::from_millis(jitter_ms);
    
    clamped_delay.saturating_add(jitter)
}

/// Classify HTTP status codes for retry decision making
///
/// # Arguments  
/// * `status` - HTTP status code to classify
///
/// # Returns
/// Error classification indicating if the error should be retried
///
/// # Performance
/// Const-time classification with optimal branch prediction
#[must_use]
#[inline]
pub const fn classify_http_status(status: StatusCode) -> ErrorClassification {
    match status.as_u16() {
        // Retryable status codes - temporary issues that should be retried
        408 | 429 | 500 | 502 | 503 | 504 | 507 => ErrorClassification::Retryable,
        
        // All other status codes - permanent issues that should not be retried
        // Includes: 2xx (success), 3xx (redirection), most 4xx (client errors), 
        // most 5xx (server errors), and unknown codes
        _ => ErrorClassification::Permanent,
    }
}

/// Classify network-level errors for retry decision making
///
/// # Arguments
/// * `error_type` - Type of network error encountered
///
/// # Returns
/// Error classification - network errors are generally retryable
///
/// # Performance
/// Const-time classification with optimal branch prediction
#[must_use]
#[inline]
pub const fn classify_network_error(error_type: NetworkErrorType) -> ErrorClassification {
    match error_type {
        NetworkErrorType::Connection | NetworkErrorType::DnsResolution | NetworkErrorType::IoTimeout | NetworkErrorType::TlsHandshake | NetworkErrorType::Generic => ErrorClassification::Retryable,
    }
}

/// Determine if an error is retryable based on various error sources
///
/// # Arguments
/// * `http_status` - Optional HTTP status code
/// * `network_error` - Optional network error type
///
/// # Returns
/// True if the error should be retried, false otherwise
///
/// # Performance
/// Zero-allocation with optimal branch prediction
#[must_use]
#[inline]
pub fn should_retry_error(
    http_status: Option<StatusCode>,
    network_error: Option<NetworkErrorType>,
) -> bool {
    // Check HTTP status first (more specific)
    if let Some(status) = http_status {
        return matches!(classify_http_status(status), ErrorClassification::Retryable);
    }
    
    // Check network error
    if let Some(net_err) = network_error {
        return matches!(classify_network_error(net_err), ErrorClassification::Retryable);
    }
    
    // Unknown error - be conservative, don't retry
    false
}

/// Get enhanced backoff delay for server throttling responses (429, 503)
///
/// # Arguments
/// * `config` - Retry configuration
/// * `base_delay` - Base retry delay
/// * `retry_after` - Optional Retry-After header value in seconds
///
/// # Returns
/// Enhanced delay for server capacity issues
///
/// # Performance
/// Zero-allocation with saturating arithmetic for safety
#[must_use]
#[inline]
pub fn server_throttling_backoff(
    config: &RetryConfig,
    base_delay: Duration,
    retry_after: Option<u64>,
) -> Duration {
    // If server provided Retry-After header, respect it
    if let Some(retry_seconds) = retry_after {
        let server_delay = Duration::from_secs(retry_seconds);
        // Use server suggestion but cap at max_delay
        return server_delay.min(config.max_delay);
    }
    
    // For server capacity issues, use longer delay than network errors
    let enhanced_delay = base_delay.saturating_mul(3);
    enhanced_delay.min(config.max_delay)
}

/// Initialize retry state with configuration
///
/// # Arguments
/// * `config` - Retry configuration
///
/// # Returns
/// Initial retry delay from configuration
///
/// # Performance
/// Zero-allocation getter with const operations
#[must_use]
#[inline]
pub const fn initial_retry_delay(config: &RetryConfig) -> Duration {
    config.initial_delay
}

/// Check if retry attempts are exhausted
///
/// # Arguments
/// * `config` - Retry configuration
/// * `current_attempt` - Current attempt number (0-based)
///
/// # Returns
/// True if no more retries should be attempted
///
/// # Performance
/// Zero-allocation comparison with const operations
#[must_use]
#[inline]
pub const fn is_retry_exhausted(config: &RetryConfig, current_attempt: usize) -> bool {
    current_attempt >= config.max_attempts
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_exponential_backoff() {
        let config = RetryConfig {
            max_attempts: 3,
            initial_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(30),
        };
        
        let delay1 = Duration::from_millis(500);
        let delay2 = exponential_backoff_with_jitter(&config, delay1, 1);
        
        // Should be approximately double (1000ms) plus jitter (0-100ms)
        assert!(delay2.as_millis() >= 1000);
        assert!(delay2.as_millis() <= 1100);
    }
    
    #[test]
    fn test_http_status_classification() {
        // Success codes
        assert_eq!(classify_http_status(StatusCode::OK), ErrorClassification::Permanent);
        
        // Retryable errors
        assert_eq!(classify_http_status(StatusCode::REQUEST_TIMEOUT), ErrorClassification::Retryable);
        assert_eq!(classify_http_status(StatusCode::TOO_MANY_REQUESTS), ErrorClassification::Retryable);
        assert_eq!(classify_http_status(StatusCode::INTERNAL_SERVER_ERROR), ErrorClassification::Retryable);
        assert_eq!(classify_http_status(StatusCode::SERVICE_UNAVAILABLE), ErrorClassification::Retryable);
        
        // Permanent errors
        assert_eq!(classify_http_status(StatusCode::NOT_FOUND), ErrorClassification::Permanent);
        assert_eq!(classify_http_status(StatusCode::FORBIDDEN), ErrorClassification::Permanent);
        assert_eq!(classify_http_status(StatusCode::UNAUTHORIZED), ErrorClassification::Permanent);
    }
    
    #[test]
    fn test_network_error_classification() {
        assert_eq!(classify_network_error(NetworkErrorType::Connection), ErrorClassification::Retryable);
        assert_eq!(classify_network_error(NetworkErrorType::DnsResolution), ErrorClassification::Retryable);
        assert_eq!(classify_network_error(NetworkErrorType::IoTimeout), ErrorClassification::Retryable);
    }
    
    #[test]
    fn test_should_retry_logic() {
        // HTTP errors take precedence
        assert!(should_retry_error(Some(StatusCode::SERVICE_UNAVAILABLE), None));
        assert!(!should_retry_error(Some(StatusCode::NOT_FOUND), None));
        
        // Network errors
        assert!(should_retry_error(None, Some(NetworkErrorType::Connection)));
        
        // Unknown errors
        assert!(!should_retry_error(None, None));
    }
    
    #[test]
    fn test_server_throttling_backoff() {
        let config = RetryConfig {
            max_attempts: 3,
            initial_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(30),
        };
        
        let base_delay = Duration::from_millis(1000);
        
        // With Retry-After header
        let delay_with_header = server_throttling_backoff(&config, base_delay, Some(5));
        assert_eq!(delay_with_header, Duration::from_secs(5));
        
        // Without Retry-After header - should be 3x base delay
        let delay_without_header = server_throttling_backoff(&config, base_delay, None);
        assert_eq!(delay_without_header, Duration::from_millis(3000));
    }
    
    #[test]
    fn test_retry_exhaustion() {
        let config = RetryConfig {
            max_attempts: 3,
            initial_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(30),
        };
        
        assert!(!is_retry_exhausted(&config, 0));
        assert!(!is_retry_exhausted(&config, 2));
        assert!(is_retry_exhausted(&config, 3));
        assert!(is_retry_exhausted(&config, 4));
    }
}