//! HTTP/2 frame parsing implementation using `AsyncStream` patterns
//!
//! Zero-allocation frame parsing with ystream streaming support.

use std::collections::HashMap;
use ystream::prelude::MessageChunk;
use ystream::{AsyncStream, emit};

use crate::protocols::frames::{FrameChunk, H2Frame};

/// HTTP/2 frame parser using `AsyncStream` patterns
pub struct H2FrameParser;

impl H2FrameParser {
    /// Safely convert frame data length to u32 for HTTP/2 protocol with bounds checking
    pub(crate) fn safe_frame_length(data_len: usize) -> Result<u32, String> {
        match u32::try_from(data_len) {
            Ok(len) if len <= 0x00FF_FFFF => Ok(len), // HTTP/2 max frame size (24 bits)
            Ok(_) => {
                tracing::error!(
                    target: "quyc::wire",
                    data_len = data_len,
                    max_frame_size = 0x00FF_FFFF,
                    "HTTP/2 frame data exceeds maximum frame size"
                );
                Err(format!(
                    "Frame data too large: {} bytes (max {})", 
                    data_len, 
                    0x00FF_FFFF
                ))
            }
            Err(_) => {
                tracing::error!(
                    target: "quyc::wire", 
                    data_len = data_len,
                    "Frame data length exceeds u32 limits"
                );
                Err(format!(
                    "Frame data length too large: {data_len} bytes"
                ))
            }
        }
    }

    /// Parse HTTP/2 frame header from raw bytes
    pub(crate) fn parse_h2_frame_header(data: &[u8], offset: usize) -> Result<(usize, u8, u8, u32), String> {
        if offset + 9 > data.len() {
            return Err("Insufficient data for frame header".to_string());
        }

        #[allow(clippy::cast_possible_truncation)]
        let length = u32::from_be_bytes([0, data[offset], data[offset + 1], data[offset + 2]]) as usize;
        let frame_type = data[offset + 3];
        let flags = data[offset + 4];
        let stream_id = u32::from_be_bytes([
            data[offset + 5] & 0x7F, // Clear reserved bit
            data[offset + 6],
            data[offset + 7],
            data[offset + 8],
        ]);

        Ok((length, frame_type, flags, stream_id))
    }

    /// Parse DATA frame (type 0x0)
    fn parse_data_frame(stream_id: u32, flags: u8, payload: &[u8]) -> H2Frame {
        H2Frame::Data {
            stream_id: u64::from(stream_id),
            data: payload.to_vec(),
            end_stream: (flags & 0x1) != 0,
        }
    }

    /// Parse HEADERS frame (type 0x1)
    fn parse_headers_frame(stream_id: u32, flags: u8, payload: &[u8]) -> H2Frame {
        let headers_map = super::hpack::parse_hpack_headers(payload);
        let headers: Vec<(String, String)> = headers_map.into_iter().collect();
        H2Frame::Headers {
            stream_id: u64::from(stream_id),
            headers,
            end_stream: (flags & 0x1) != 0,
            end_headers: (flags & 0x4) != 0,
        }
    }

    /// Parse PRIORITY frame (type 0x2)
    fn parse_priority_frame(stream_id: u32, payload: &[u8]) -> H2Frame {
        if payload.len() >= 5 {
            let dependency = u32::from_be_bytes([
                payload[0] & 0x7F,
                payload[1],
                payload[2],
                payload[3],
            ]);
            let exclusive = (payload[0] & 0x80) != 0;
            let weight = payload[4];
            H2Frame::Priority {
                stream_id: u64::from(stream_id),
                dependency: u64::from(dependency),
                weight,
                exclusive,
            }
        } else {
            H2Frame::bad_chunk("Invalid PRIORITY frame".to_string())
        }
    }

    /// Parse `RST_STREAM` frame (type 0x3)
    fn parse_rst_stream_frame(stream_id: u32, payload: &[u8]) -> H2Frame {
        if payload.len() >= 4 {
            let error_code = u32::from_be_bytes([
                payload[0], payload[1], payload[2], payload[3],
            ]);
            H2Frame::RstStream {
                stream_id: u64::from(stream_id),
                error_code,
            }
        } else {
            H2Frame::bad_chunk("Invalid RST_STREAM frame".to_string())
        }
    }

    /// Parse SETTINGS frame (type 0x4)
    fn parse_settings_frame(payload: &[u8]) -> H2Frame {
        let settings_map = Self::parse_settings(payload);
        let settings: Vec<(u16, u32)> = settings_map.into_iter().collect();
        H2Frame::Settings { settings }
    }

    /// Parse PING frame (type 0x6)
    fn parse_ping_frame(payload: &[u8]) -> H2Frame {
        if payload.len() >= 8 {
            let mut data = [0u8; 8];
            data.copy_from_slice(&payload[0..8]);
            H2Frame::Ping { data }
        } else {
            H2Frame::bad_chunk("Invalid PING frame".to_string())
        }
    }

    /// Parse GOAWAY frame (type 0x7)
    fn parse_goaway_frame(payload: &[u8]) -> H2Frame {
        if payload.len() >= 8 {
            let last_stream_id = u32::from_be_bytes([
                payload[0] & 0x7F,
                payload[1],
                payload[2],
                payload[3],
            ]);
            let error_code = u32::from_be_bytes([
                payload[4], payload[5], payload[6], payload[7],
            ]);
            let debug_data = payload[8..].to_vec();
            H2Frame::GoAway {
                last_stream_id: u64::from(last_stream_id),
                error_code,
                debug_data,
            }
        } else {
            H2Frame::bad_chunk("Invalid GOAWAY frame".to_string())
        }
    }

    /// Parse `WINDOW_UPDATE` frame (type 0x8)
    fn parse_window_update_frame(stream_id: u32, payload: &[u8]) -> H2Frame {
        if payload.len() >= 4 {
            let increment = u32::from_be_bytes([
                payload[0] & 0x7F,
                payload[1],
                payload[2],
                payload[3],
            ]);
            H2Frame::WindowUpdate {
                stream_id: u64::from(stream_id),
                increment,
            }
        } else {
            H2Frame::bad_chunk("Invalid WINDOW_UPDATE frame".to_string())
        }
    }

    /// Parse individual H2 frame by type
    pub(crate) fn parse_h2_frame_by_type(frame_type: u8, flags: u8, stream_id: u32, payload: &[u8]) -> H2Frame {
        match frame_type {
            0x0 => Self::parse_data_frame(stream_id, flags, payload),
            0x1 => Self::parse_headers_frame(stream_id, flags, payload),
            0x2 => Self::parse_priority_frame(stream_id, payload),
            0x3 => Self::parse_rst_stream_frame(stream_id, payload),
            0x4 => Self::parse_settings_frame(payload),
            0x6 => Self::parse_ping_frame(payload),
            0x7 => Self::parse_goaway_frame(payload),
            0x8 => Self::parse_window_update_frame(stream_id, payload),
            _ => H2Frame::bad_chunk(format!("Unknown frame type: {frame_type}")),
        }
    }

    /// Parse H2 frames from raw bytes using `AsyncStream`
    #[must_use] 
    pub fn parse_frames_streaming(data: Vec<u8>) -> AsyncStream<FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            let mut offset = 0;
            let data_len = data.len();

            while offset + 9 <= data_len {
                // Parse frame header
                let (length, frame_type, flags, stream_id) = match Self::parse_h2_frame_header(&data, offset) {
                    Ok(header) => header,
                    Err(err) => {
                        emit!(sender, FrameChunk::H2(H2Frame::bad_chunk(err)));
                        break;
                    }
                };

                offset += 9;

                if offset + length > data_len {
                    emit!(
                        sender,
                        FrameChunk::H2(H2Frame::bad_chunk(format!(
                            "Failed to parse frame at offset {}: {}",
                            offset, "Incomplete frame data"
                        )))
                    );
                    break;
                }

                let payload = &data[offset..offset + length];
                offset += length;

                // Parse frame using helper function
                let frame = Self::parse_h2_frame_by_type(frame_type, flags, stream_id, payload);
                emit!(sender, FrameChunk::H2(frame.clone()));
            }
        })
    }

    /// Parse settings payload
    fn parse_settings(payload: &[u8]) -> HashMap<u16, u32> {
        let mut settings = HashMap::new();
        let mut offset = 0;

        while offset + 6 <= payload.len() {
            let id = u16::from_be_bytes([payload[offset], payload[offset + 1]]);
            let value = u32::from_be_bytes([
                payload[offset + 2],
                payload[offset + 3],
                payload[offset + 4],
                payload[offset + 5],
            ]);
            settings.insert(id, value);
            offset += 6;
        }

        settings
    }
}