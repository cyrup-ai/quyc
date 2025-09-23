//! HTTP/3 frame parsing implementation using `AsyncStream` patterns
//!
//! Zero-allocation frame parsing with ystream streaming support.

use ystream::prelude::MessageChunk;
use ystream::{AsyncStream, emit};

use crate::protocols::frames::{FrameChunk, H3Frame};

/// HTTP/3 frame parser using `AsyncStream` patterns
pub struct H3FrameParser;

impl H3FrameParser {
    /// Parse H3 frame header from raw bytes (HTTP/3 uses variable-length integer encoding)
    pub(crate) fn parse_h3_frame_header(
        data: &[u8],
        offset: usize,
    ) -> Result<(u64, usize, usize), String> {
        if offset >= data.len() {
            return Err("Insufficient data for frame header".to_string());
        }

        // Parse frame type (variable-length integer)
        let (frame_type, type_bytes) = Self::parse_varint(data, offset)?;
        let type_offset = offset + type_bytes;

        // Parse frame length (variable-length integer)
        let (frame_len_u64, len_bytes) = Self::parse_varint(data, type_offset)?;
        let header_len = type_bytes + len_bytes;

        #[allow(clippy::cast_possible_truncation)]
        let frame_len = frame_len_u64 as usize; // Convert u64 to usize for array indexing

        Ok((frame_type, frame_len, header_len))
    }

    /// Parse variable-length integer (QUIC varint encoding)
    pub(crate) fn parse_varint(data: &[u8], offset: usize) -> Result<(u64, usize), String> {
        if offset >= data.len() {
            return Err("Insufficient data for varint".to_string());
        }

        let first_byte = data[offset];
        let prefix = first_byte >> 6;

        match prefix {
            0b00 => Ok((u64::from(first_byte & 0x3F), 1)),
            0b01 => {
                if offset + 2 > data.len() {
                    return Err("Insufficient data for 2-byte varint".to_string());
                }
                let value = u16::from_be_bytes([first_byte & 0x3F, data[offset + 1]]);
                Ok((u64::from(value), 2))
            }
            0b10 => {
                if offset + 4 > data.len() {
                    return Err("Insufficient data for 4-byte varint".to_string());
                }
                let mut bytes = [0u8; 4];
                bytes[0] = first_byte & 0x3F;
                bytes[1..4].copy_from_slice(&data[offset + 1..offset + 4]);
                let value = u32::from_be_bytes(bytes);
                Ok((u64::from(value), 4))
            }
            0b11 => {
                if offset + 8 > data.len() {
                    return Err("Insufficient data for 8-byte varint".to_string());
                }
                let mut bytes = [0u8; 8];
                bytes[0] = first_byte & 0x3F;
                bytes[1..8].copy_from_slice(&data[offset + 1..offset + 8]);
                let value = u64::from_be_bytes(bytes);
                Ok((value, 8))
            }
            _ => unreachable!(),
        }
    }

    /// Parse H3 frame by type
    pub(crate) fn parse_h3_frame_by_type(frame_type: u64, payload: &[u8]) -> H3Frame {
        match frame_type {
            0x0 => {
                // DATA frame
                H3Frame::Data {
                    stream_id: 0, // Stream ID is handled at the QUIC layer
                    data: payload.to_vec(),
                }
            }
            0x1 => {
                // HEADERS frame
                let headers = super::qpack::parse_qpack_headers(payload);
                H3Frame::Headers {
                    stream_id: 0, // Stream ID is handled at the QUIC layer
                    headers,
                }
            }
            0x3 => {
                // CANCEL_PUSH frame
                let (push_id, _) = Self::parse_varint(payload, 0).unwrap_or((0, 0));
                H3Frame::CancelPush { push_id }
            }
            0x4 => {
                // SETTINGS frame
                let settings_map = Self::parse_h3_settings(payload);
                let settings: Vec<(u64, u64)> = settings_map.into_iter().collect();
                H3Frame::Settings { settings }
            }
            0x5 => {
                // PUSH_PROMISE frame
                let (push_id, offset) = Self::parse_varint(payload, 0).unwrap_or((0, 0));
                let headers = if offset < payload.len() {
                    super::qpack::parse_qpack_headers(&payload[offset..])
                } else {
                    vec![]
                };
                H3Frame::PushPromise { push_id, headers }
            }
            0x7 => {
                // GOAWAY frame
                let (stream_id, _) = Self::parse_varint(payload, 0).unwrap_or((0, 0));
                H3Frame::GoAway { stream_id }
            }
            0xd => {
                // MAX_PUSH_ID frame
                let (push_id, _) = Self::parse_varint(payload, 0).unwrap_or((0, 0));
                H3Frame::MaxPushId { push_id }
            }
            _ => {
                // Unknown frame type - return error frame
                H3Frame::bad_chunk(format!("Unknown H3 frame type: {frame_type:x}"))
            }
        }
    }

    /// Parse H3 frames from raw bytes using `AsyncStream`
    #[must_use]
    pub fn parse_frames_streaming(data: Vec<u8>) -> AsyncStream<FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let mut offset = 0;
            let data_len = data.len();

            while offset < data_len {
                // Parse frame header
                let (frame_type, frame_len, header_len) =
                    match Self::parse_h3_frame_header(&data, offset) {
                        Ok(result) => result,
                        Err(err) => {
                            emit!(sender, FrameChunk::H3(H3Frame::bad_chunk(err)));
                            break;
                        }
                    };

                offset += header_len;

                if offset + frame_len > data_len {
                    emit!(
                        sender,
                        FrameChunk::H3(H3Frame::bad_chunk("Incomplete frame data".to_string()))
                    );
                    break;
                }

                let payload = &data[offset..offset + frame_len];
                offset += frame_len;

                // Parse frame using helper function
                let frame = Self::parse_h3_frame_by_type(frame_type, payload);
                emit!(sender, FrameChunk::H3(frame));
            }
        })
    }

    /// Read varint from buffer using streaming pattern
    #[must_use]
    pub fn read_varint_streaming(data: Vec<u8>, stream_id: u64) -> AsyncStream<FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let mut value = 0u64;
            let mut shift = 0;

            for &byte in &data {
                value |= u64::from(byte & 0x7F) << shift;

                if byte & 0x80 == 0 {
                    // Successfully parsed varint - emit as data frame
                    let data_frame = H3Frame::Data {
                        stream_id,
                        data: value.to_be_bytes().to_vec(),
                    };
                    emit!(sender, FrameChunk::H3(data_frame));
                    return;
                }

                shift += 7;
                if shift >= 64 {
                    emit!(
                        sender,
                        FrameChunk::bad_chunk("Varint too large".to_string())
                    );
                    return;
                }
            }

            emit!(
                sender,
                FrameChunk::bad_chunk("Incomplete varint".to_string())
            );
        })
    }

    /// Read varint from buffer (legacy helper)
    ///
    /// Decodes variable-length integers from HTTP/3 and QUIC protocol data.
    /// Uses LEB128-style encoding with continuation bits.
    ///
    /// # Arguments
    /// * `data` - Input byte slice containing the encoded varint
    ///
    /// # Returns
    /// Tuple of (`decoded_value`, `bytes_consumed`) on success
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - Varint encoding is incomplete (missing continuation bytes)
    /// - Varint value exceeds 64-bit limits during decoding
    /// - Input data is malformed or truncated
    pub fn read_varint(data: &[u8]) -> Result<(u64, usize), String> {
        let mut value = 0u64;
        let mut shift = 0;
        let mut bytes_read = 0;

        for &byte in data {
            bytes_read += 1;
            value |= u64::from(byte & 0x7F) << shift;

            if byte & 0x80 == 0 {
                return Ok((value, bytes_read));
            }

            shift += 7;
            if shift >= 64 {
                return Err("Varint too large".to_string());
            }
        }

        Err("Incomplete varint".to_string())
    }

    /// Parse H3 settings
    pub(crate) fn parse_h3_settings(payload: &[u8]) -> std::collections::HashMap<u64, u64> {
        let mut settings = std::collections::HashMap::new();
        let mut offset = 0;

        while offset < payload.len() {
            if let Ok((id, id_len)) = Self::read_varint(&payload[offset..]) {
                offset += id_len;
                if let Ok((value, value_len)) = Self::read_varint(&payload[offset..]) {
                    offset += value_len;
                    settings.insert(id, value);
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        settings
    }
}
