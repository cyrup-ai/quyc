//! Public interface for wire protocol operations
//!
//! Exposes HPACK and QPACK functionality for testing and integration

use std::collections::HashMap;

/// Public interface for wire protocol operations
/// Exposes HPACK and QPACK functionality for testing and integration
pub struct WireProtocol;

impl WireProtocol {
    /// Parse HPACK headers from byte payload
    #[must_use]
    pub fn parse_hpack_headers(payload: &[u8]) -> HashMap<String, String> {
        super::h2::hpack::parse_hpack_headers(payload)
    }

    /// Parse QPACK headers from byte payload  
    #[must_use]
    pub fn parse_qpack_headers(payload: &[u8]) -> HashMap<String, String> {
        let headers_vec = super::h3::qpack::parse_qpack_headers(payload);
        headers_vec.into_iter().collect()
    }

    /// Serialize HPACK headers to byte payload
    #[must_use]
    pub fn serialize_hpack_headers(headers: &HashMap<String, String>) -> Vec<u8> {
        let headers_vec: Vec<(String, String)> = headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        super::h2::hpack::serialize_hpack_headers(&headers_vec)
    }

    /// Serialize QPACK headers to byte payload
    #[must_use]
    pub fn serialize_qpack_headers(headers: &HashMap<String, String>) -> Vec<u8> {
        super::h3::qpack::serialize_qpack_headers(headers)
    }

    /// Decode HPACK integer with specified prefix bits
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - HPACK integer decoding fails due to invalid encoding
    /// - Payload buffer is too short for the integer representation
    /// - Prefix bits value is invalid or unsupported
    pub fn decode_integer(
        payload: &[u8],
        offset: usize,
        prefix_bits: u8,
    ) -> Result<(u64, usize), String> {
        super::h2::hpack::decode_hpack_integer(payload, offset, prefix_bits.into())
    }

    /// Decode QPACK integer with specified prefix bits
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - QPACK integer decoding fails due to invalid encoding
    /// - Payload buffer is too short for the integer representation  
    /// - Prefix bits value is invalid or unsupported
    pub fn decode_qpack_integer(
        payload: &[u8],
        offset: usize,
        prefix_bits: u8,
    ) -> Result<(u64, usize), String> {
        super::h3::qpack::decode_qpack_integer(payload, offset, prefix_bits.into())
    }

    /// Decode HPACK string (with or without Huffman encoding)
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - HPACK string decoding fails due to invalid encoding
    /// - Huffman decoding fails for compressed strings
    /// - Payload buffer is too short or corrupted
    pub fn decode_string(payload: &[u8], offset: usize) -> Result<(String, usize), String> {
        super::h2::hpack::decode_hpack_string(&payload[offset..])
    }
}
