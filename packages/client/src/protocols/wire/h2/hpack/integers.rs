//! HPACK integer encoding and decoding per RFC 7541

/// Decode HPACK integer with prefix
///
/// Decodes variable-length integers from HPACK compressed headers according to RFC 7541.
/// Supports prefix encoding where the first N bits of the first byte are used for the integer.
///
/// # Arguments
/// * `data` - Input byte slice containing the encoded integer
/// * `offset` - Starting byte position within the data slice
/// * `prefix_bits` - Number of bits in the first byte used for the integer (1-8)
///
/// # Returns
/// Tuple of (`decoded_value`, `bytes_consumed`) on success
///
/// # Errors
/// Returns `String` error if:
/// - Input data is insufficient (offset beyond data length)
/// - Multi-byte integer is incomplete (truncated data)
/// - Integer value exceeds 64-bit limits during decoding
/// - HPACK integer encoding is malformed or corrupt
pub fn decode_hpack_integer(data: &[u8], offset: usize, prefix_bits: usize) -> Result<(u64, usize), String> {
    if offset >= data.len() {
        return Err("Insufficient data".to_string());
    }
    
    let mask = (1u64 << prefix_bits) - 1;
    let mask_u8 = u8::try_from(mask).unwrap_or(0xFF); // mask is always ≤ 255 for valid prefix_bits
    let mut value = u64::from(data[offset] & mask_u8);
    let mut bytes_read = 1;
    
    if value < mask {
        return Ok((value, bytes_read));
    }
    
    // Multi-byte integer
    let mut m = 0;
    loop {
        if offset + bytes_read >= data.len() {
            return Err("Incomplete integer".to_string());
        }
        
        let byte = data[offset + bytes_read];
        bytes_read += 1;
        
        value += u64::from(byte & 0x7F) << m;
        m += 7;
        
        if byte & 0x80 == 0 {
            break;
        }
        
        if m >= 64 {
            return Err("Integer too large".to_string());
        }
    }
    
    Ok((value, bytes_read))
}

/// Encode HPACK integer with prefix
pub fn encode_hpack_integer(buffer: &mut Vec<u8>, mut value: u64, prefix_bits: usize, first_byte: u8) {
    let mask = (1u64 << prefix_bits) - 1;
    
    if value < mask {
        let value_u8 = u8::try_from(value).unwrap_or(0); // value < mask ≤ 255
        buffer.push(first_byte | value_u8);
        return;
    }
    
    let mask_u8 = u8::try_from(mask).unwrap_or(0xFF); // mask is always ≤ 255 for valid prefix_bits
    buffer.push(first_byte | mask_u8);
    value -= mask;
    
    while value >= 128 {
        let value_low_u8 = u8::try_from(value & 0x7F).unwrap_or(0); // Only low 7 bits
        buffer.push(0x80 | value_low_u8);
        value >>= 7;
    }
    
    let final_value_u8 = u8::try_from(value).unwrap_or(0); // value < 128
    buffer.push(final_value_u8);
}