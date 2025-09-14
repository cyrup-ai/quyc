//! HTTP/3 connection utility functions
//!
//! This module contains helper functions for HTTP/3 operations,
//! particularly header extraction and data processing utilities.

/// Extract H3 headers from request data dynamically (fallback for raw data transmission)
pub(super) fn extract_headers_from_data(data: &[u8]) -> Vec<quiche::h3::Header> {
    // This function is used by send_data method for raw data transmission
    // For proper HTTP requests, use send_request_separated with structured components
    
    // For non-HTTP text data, create default headers with POST method
    let default_headers = vec![
        quiche::h3::Header::new(b":method", b"POST"),
        quiche::h3::Header::new(b":scheme", b"https"),
        quiche::h3::Header::new(b":authority", b"localhost"),
        quiche::h3::Header::new(b":path", b"/data"),
        quiche::h3::Header::new(b"content-type", b"application/octet-stream"),
        quiche::h3::Header::new(b"content-length", data.len().to_string().as_bytes()),
    ];
    
    default_headers
}