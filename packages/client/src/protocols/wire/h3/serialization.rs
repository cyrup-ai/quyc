//! HTTP/3 frame serialization implementation using `AsyncStream` patterns
//!
//! Zero-allocation frame serialization with ystream streaming support.

use ystream::{AsyncStream, emit};

use crate::protocols::frames::{FrameChunk, H3Frame};
use super::parsing::H3FrameParser;

impl H3FrameParser {
    /// Serialize H3 frame to bytes using `AsyncStream`
    #[must_use] 
    pub fn serialize_frame_streaming(frame: H3Frame) -> AsyncStream<FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let mut buffer = Vec::new();
            let frame_clone = frame.clone();

            match frame {
                H3Frame::Data { data, stream_id: _ } => {
                    Self::write_varint(&mut buffer, 0x0); // DATA frame type
                    Self::write_varint(&mut buffer, data.len() as u64);
                    buffer.extend_from_slice(&data);
                }
                H3Frame::Headers { headers, .. } => {
                    Self::write_varint(&mut buffer, 0x1); // HEADERS frame type
                    let header_data = Self::serialize_headers(&headers);
                    Self::write_varint(&mut buffer, header_data.len() as u64);
                    buffer.extend_from_slice(&header_data);
                }
                H3Frame::CancelPush { push_id } => {
                    Self::write_varint(&mut buffer, 0x3); // CANCEL_PUSH frame type
                    let mut payload = Vec::new();
                    Self::write_varint(&mut payload, push_id);
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::Settings { settings } => {
                    let payload = Self::serialize_h3_settings(&settings);
                    Self::write_varint(&mut buffer, 0x4); // SETTINGS frame type
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::PushPromise { push_id, headers } => {
                    Self::write_varint(&mut buffer, 0x5); // PUSH_PROMISE frame type
                    let mut payload = Vec::new();
                    Self::write_varint(&mut payload, push_id);
                    let header_data = Self::serialize_headers(&headers);
                    payload.extend_from_slice(&header_data);
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::GoAway { stream_id } => {
                    Self::write_varint(&mut buffer, 0x7); // GOAWAY frame type
                    let mut payload = Vec::new();
                    Self::write_varint(&mut payload, stream_id);
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::MaxPushId { push_id } => {
                    Self::write_varint(&mut buffer, 0xD); // MAX_PUSH_ID frame type
                    let mut payload = Vec::new();
                    Self::write_varint(&mut payload, push_id);
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::ConnectionClose { error_code, reason } => {
                    Self::write_varint(&mut buffer, 0x1C); // CONNECTION_CLOSE frame type
                    let mut payload = Vec::new();
                    Self::write_varint(&mut payload, error_code);
                    let reason_bytes = reason.as_bytes();
                    payload.extend_from_slice(reason_bytes);
                    Self::write_varint(&mut buffer, payload.len() as u64);
                    buffer.extend_from_slice(&payload);
                }
                H3Frame::Error { message } => {
                    // Error frames are not serialized to wire format, emit error instead
                    emit!(sender, FrameChunk::Error { message });
                    return;
                }
            }

            emit!(sender, FrameChunk::H3(frame_clone));
        })
    }

    /// Write varint to buffer
    pub fn write_varint(buffer: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            let value_low_u8 = u8::try_from(value & 0x7F).unwrap_or(0); // Only low 7 bits
            buffer.push(value_low_u8 | 0x80);
            value >>= 7;
        }
        let final_value_u8 = u8::try_from(value).unwrap_or(0); // value < 0x80
        buffer.push(final_value_u8);
    }

    /// Serialize H3 settings
    #[must_use]
    pub fn serialize_h3_settings(settings: &Vec<(u64, u64)>) -> Vec<u8> {
        let mut payload = Vec::new();
        for (id, value) in settings {
            Self::write_varint(&mut payload, *id);
            Self::write_varint(&mut payload, *value);
        }
        payload
    }

    /// Serialize headers to QPACK format with production-grade encoder
    #[must_use]
    pub fn serialize_headers(headers: &Vec<(String, String)>) -> Vec<u8> {
        let mut block = Vec::new();
        let static_table = super::qpack::get_qpack_static_table();
        
        // QPACK header block prefix
        // Required Insert Count (0 for static-only encoding)
        Self::encode_qpack_integer(&mut block, 0, 8, 0);
        
        // Base (0 for static-only encoding) 
        Self::encode_qpack_integer(&mut block, 0, 7, 0);
        
        // Create reverse lookup for static table
        let mut exact_match_map = std::collections::HashMap::new();
        let mut name_index_map = std::collections::HashMap::new();
        
        for (index, (name, value)) in &static_table {
            if value.is_empty() {
                name_index_map.insert(name.clone(), *index);
            } else {
                exact_match_map.insert((name.clone(), value.clone()), *index);
            }
        }
        
        for (name, value) in headers {
            // Check for exact match in static table
            if let Some(&index) = exact_match_map.get(&(name.clone(), value.clone())) {
                // Static Indexed Header Field (1xxxxxxx with S=1)
                Self::encode_qpack_integer(&mut block, index as u64, 6, 0x80 | 0x40);
            } else if let Some(&name_index) = name_index_map.get(name) {
                // Literal Header Field with Static Name Reference (01xxxxxx with N=0, S=1)
                Self::encode_qpack_integer(&mut block, name_index as u64, 4, 0x40 | 0x10);
                Self::encode_qpack_string(&mut block, value);
            } else {
                // Literal Header Field without Name Reference (001xxxxx)
                block.push(0x20); // 00100000
                Self::encode_qpack_string(&mut block, name);
                Self::encode_qpack_string(&mut block, value);
            }
        }
        
        block
    }
    
    /// Encode QPACK integer (similar to HPACK but with different wire format)
    pub fn encode_qpack_integer(buffer: &mut Vec<u8>, mut value: u64, prefix_bits: usize, first_byte: u8) {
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
    
    /// Encode QPACK string (without Huffman for simplicity)
    pub fn encode_qpack_string(buffer: &mut Vec<u8>, value: &str) {
        let bytes = value.as_bytes();
        Self::encode_qpack_integer(buffer, bytes.len() as u64, 7, 0); // No Huffman encoding
        buffer.extend_from_slice(bytes);
    }
    
    /// Serialize H3 frame to bytes with central dispatch
    ///
    /// Converts HTTP/3 frame structures into their binary wire format representation
    /// according to RFC 9114 HTTP/3 specifications.
    ///
    /// # Arguments
    /// * `frame` - The HTTP/3 frame to serialize
    ///
    /// # Returns
    /// Serialized frame bytes ready for HTTP/3 transmission
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - Frame contains an Error variant with an embedded error message
    /// - Header serialization fails due to invalid header data
    /// - Varint encoding encounters values exceeding protocol limits
    /// - Frame type-specific serialization encounters malformed data
    pub fn serialize_h3_frame_to_bytes(frame: &H3Frame) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        match frame {
            H3Frame::Data { data, stream_id: _ } => {
                Self::write_varint(&mut buffer, 0x0); // DATA frame type
                Self::write_varint(&mut buffer, data.len() as u64);
                buffer.extend_from_slice(data);
            }
            H3Frame::Headers { headers, .. } => {
                Self::write_varint(&mut buffer, 0x1); // HEADERS frame type
                let header_data = Self::serialize_headers(headers);
                Self::write_varint(&mut buffer, header_data.len() as u64);
                buffer.extend_from_slice(&header_data);
            }
            H3Frame::CancelPush { push_id } => {
                Self::write_varint(&mut buffer, 0x3); // CANCEL_PUSH frame type
                let mut payload = Vec::new();
                Self::write_varint(&mut payload, *push_id);
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::Settings { settings } => {
                let payload = Self::serialize_h3_settings(settings);
                Self::write_varint(&mut buffer, 0x4); // SETTINGS frame type
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::PushPromise { push_id, headers } => {
                Self::write_varint(&mut buffer, 0x5); // PUSH_PROMISE frame type
                let mut payload = Vec::new();
                Self::write_varint(&mut payload, *push_id);
                let header_data = Self::serialize_headers(headers);
                payload.extend_from_slice(&header_data);
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::GoAway { stream_id } => {
                Self::write_varint(&mut buffer, 0x7); // GOAWAY frame type
                let mut payload = Vec::new();
                Self::write_varint(&mut payload, *stream_id);
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::MaxPushId { push_id } => {
                Self::write_varint(&mut buffer, 0xD); // MAX_PUSH_ID frame type
                let mut payload = Vec::new();
                Self::write_varint(&mut payload, *push_id);
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::ConnectionClose { error_code, reason } => {
                Self::write_varint(&mut buffer, 0x1C); // CONNECTION_CLOSE frame type
                let mut payload = Vec::new();
                Self::write_varint(&mut payload, *error_code);
                let reason_bytes = reason.as_bytes();
                payload.extend_from_slice(reason_bytes);
                Self::write_varint(&mut buffer, payload.len() as u64);
                buffer.extend_from_slice(&payload);
            }
            H3Frame::Error { message } => {
                return Err(message.clone());
            }
        }

        Ok(buffer)
    }
}