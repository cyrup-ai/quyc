//! Connection management and verification logic
//!
//! Handles connection success verification and protocol-specific connection decisions.

use std::sync::Arc;
use http::Version;

use crate::protocols::intelligence::ProtocolIntelligence;
use crate::http::{HttpRequest, HttpResponse};

/// Connection management operations for `AutoStrategy`
pub struct ConnectionManager {
    /// Protocol intelligence for connection decisions
    intelligence: Arc<ProtocolIntelligence>,
}

impl ConnectionManager {
    /// Create new connection manager
    #[must_use]
    pub fn new(intelligence: Arc<ProtocolIntelligence>) -> Self {
        Self { intelligence }
    }
    
    /// Verify if response indicates successful connection
    pub fn verify_connection_success(&self, response: &HttpResponse) -> bool {
        // For streaming responses, we check if the connection was actually established
        
        // If status indicates error, connection failed
        if response.is_error() {
            tracing::debug!("Connection failed: status code indicates error");
            return false;
        }
        
        // For HTTP/3, check for actual response data to determine success
        if response.version() == Version::HTTP_3 {
            // Check if we have headers (indicates successful handshake)
            let headers = response.headers();
            if headers.is_empty() {
                tracing::debug!("HTTP/3 connection failed: no headers received");
                return false;
            }
            
            // Try to get body data to verify data flow using streaming approach
            // Since we have a reference, we can't consume the response, so we'll
            // just check if the response looks valid instead of actually reading body
            if response.status() == 0 {
                tracing::debug!("HTTP/3 connection failed: no status received");
                return false;
            }
            tracing::debug!("HTTP/3 connection verified: valid response status received");
        }
        
        true
    }
    
    /// Check if this request should skip HTTP/3 entirely
    pub fn should_skip_http3(&self, request: &HttpRequest) -> bool {
        let url = request.url();
        
        // Skip HTTP/3 for localhost/127.0.0.1 over HTTP (not HTTPS)
        if url.scheme() == "http"
            && let Some(host) = url.host_str()
                && (host == "localhost" || host == "127.0.0.1" || host == "::1") {
                    tracing::debug!("Skipping HTTP/3 for {} over HTTP - QUIC requires HTTPS", host);
                    return true;
                }
        
        false
    }
}