//! HPACK string encoding and decoding with Huffman support

use super::integers::{decode_hpack_integer, encode_hpack_integer};
use super::huffman::huffman_decode;

/// Decode HPACK string (with optional Huffman decoding)
///
/// Decodes string literals from HPACK compressed headers according to RFC 7541.
/// Supports both plain and Huffman-encoded strings based on the H bit in the first byte.
///
/// # Arguments
/// * `data` - Input byte slice containing the encoded string with length prefix
///
/// # Returns
/// Tuple of (`decoded_string`, `bytes_consumed`) on success
///
/// # Errors
/// Returns `String` error if:
/// - Input data is empty or insufficient for string length prefix
/// - String length value exceeds platform size limits (usize overflow)
/// - Declared string length exceeds available data in the input slice
/// - HPACK integer decoding fails for the length prefix
/// - UTF-8 conversion issues during string decoding
pub fn decode_hpack_string(data: &[u8]) -> Result<(String, usize), String> {
    if data.is_empty() {
        return Err("Empty string data".to_string());
    }
    
    let huffman = data[0] & 0x80 == 0x80;
    let (length, length_bytes) = decode_hpack_integer(data, 0, 7)?;
    
    let length_usize = usize::try_from(length).map_err(|_| "String length too large".to_string())?;
    if length_bytes + length_usize > data.len() {
        return Err("String length exceeds data".to_string());
    }
    
    let string_data = &data[length_bytes..length_bytes + length_usize];
    
    let decoded = if huffman {
        huffman_decode(string_data)?
    } else {
        String::from_utf8_lossy(string_data).to_string()
    };
    
    #[allow(clippy::cast_possible_truncation)]
    Ok((decoded, length_bytes + length as usize))
}

/// Encode HPACK string (without Huffman for simplicity)
pub fn encode_hpack_string(buffer: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    encode_hpack_integer(buffer, bytes.len() as u64, 7, 0); // No Huffman encoding
    buffer.extend_from_slice(bytes);
}