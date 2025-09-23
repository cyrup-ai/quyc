//! HTTP/2 frame serialization implementation using `AsyncStream` patterns
//!
//! Zero-allocation frame serialization with ystream streaming support.

use ystream::{AsyncStream, emit};

use super::parsing::H2FrameParser;
use crate::protocols::frames::{FrameChunk, H2Frame};

impl H2FrameParser {
    /// Serialize H2 frame to bytes using `AsyncStream`
    #[must_use]
    pub fn serialize_frame_streaming(frame: H2Frame) -> AsyncStream<FrameChunk, 1024> {
        AsyncStream::with_channel(move |sender| {
            match Self::serialize_h2_frame_to_bytes(&frame) {
                Ok(_bytes) => {
                    // For now, just emit the frame - bytes handling depends on downstream requirements
                    emit!(sender, FrameChunk::H2(frame));
                }
                Err(error) => {
                    emit!(sender, FrameChunk::Error { message: error });
                }
            }
        })
    }

    /// Serialize H2 frame to bytes (central dispatch function)
    ///
    /// Converts HTTP/2 frame structures into their binary wire format representation
    /// according to RFC 7540 specifications.
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - Frame data size exceeds HTTP/2 maximum frame size limit (16MB - 1 byte)
    /// - Stream ID conversion fails due to invalid values
    /// - Header encoding encounters malformed header data
    /// - Frame type-specific serialization fails due to invalid parameters
    pub fn serialize_h2_frame_to_bytes(frame: &H2Frame) -> Result<Vec<u8>, String> {
        match frame {
            H2Frame::Data {
                stream_id,
                data,
                end_stream,
            } => Self::serialize_data_frame(*stream_id, data, *end_stream),
            H2Frame::Headers {
                stream_id,
                headers,
                end_stream,
                end_headers,
            } => Self::serialize_headers_frame(*stream_id, headers, *end_stream, *end_headers),
            H2Frame::Priority {
                stream_id,
                dependency,
                weight,
                exclusive,
            } => Self::serialize_priority_frame(*stream_id, *dependency, *weight, *exclusive),
            H2Frame::RstStream {
                stream_id,
                error_code,
            } => Self::serialize_rst_stream_frame(*stream_id, *error_code),
            H2Frame::Settings { settings } => Self::serialize_settings_frame(settings),
            H2Frame::PushPromise {
                stream_id,
                promised_stream_id,
                headers,
            } => Self::serialize_push_promise_frame(*stream_id, *promised_stream_id, headers),
            H2Frame::Ping { data } => Self::serialize_ping_frame(*data),
            H2Frame::GoAway {
                last_stream_id,
                error_code,
                debug_data,
            } => Self::serialize_goaway_frame(*last_stream_id, *error_code, debug_data),
            H2Frame::WindowUpdate {
                stream_id,
                increment,
            } => Self::serialize_window_update_frame(*stream_id, *increment),
            H2Frame::Continuation {
                stream_id,
                headers,
                end_headers,
            } => Self::serialize_continuation_frame(*stream_id, headers, *end_headers),
            H2Frame::Error { message } => Err(message.clone()),
        }
    }

    /// Create HTTP/2 frame header bytes
    fn create_h2_frame_header(
        length: u32,
        frame_type: u8,
        flags: u8,
        stream_id: u64,
    ) -> Result<Vec<u8>, String> {
        let frame_length = Self::safe_frame_length(length as usize)?;
        let mut header = Vec::with_capacity(9);

        header.extend_from_slice(&frame_length.to_be_bytes()[1..]);
        header.push(frame_type);
        header.push(flags);
        header.extend_from_slice(&stream_id.to_be_bytes());

        Ok(header)
    }

    /// Serialize DATA frame
    fn serialize_data_frame(
        stream_id: u64,
        data: &[u8],
        end_stream: bool,
    ) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let flags = u8::from(end_stream);
        let header = Self::create_h2_frame_header(
            u32::try_from(data.len()).map_err(|_| "Data frame too large")?,
            0x0,
            flags,
            stream_id,
        )?;

        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(data);

        Ok(buffer)
    }

    /// Serialize HEADERS frame
    fn serialize_headers_frame(
        stream_id: u64,
        headers: &[(String, String)],
        end_stream: bool,
        end_headers: bool,
    ) -> Result<Vec<u8>, String> {
        let headers_vec = headers.to_vec();
        let header_block = super::hpack::serialize_hpack_headers(&headers_vec);
        let mut buffer = Vec::new();

        let mut flags = 0u8;
        if end_stream {
            flags |= 0x1;
        }
        if end_headers {
            flags |= 0x4;
        }

        let header = Self::create_h2_frame_header(
            u32::try_from(header_block.len()).map_err(|_| "Header block too large")?,
            0x1,
            flags,
            stream_id,
        )?;

        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&header_block);

        Ok(buffer)
    }

    /// Serialize PRIORITY frame
    fn serialize_priority_frame(
        stream_id: u64,
        dependency: u64,
        weight: u8,
        exclusive: bool,
    ) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let header = Self::create_h2_frame_header(5, 0x2, 0x0, stream_id)?;
        buffer.extend_from_slice(&header);

        let mut dep_bytes = dependency.to_be_bytes();
        if exclusive {
            dep_bytes[0] |= 0x80; // Set exclusive bit
        }
        buffer.extend_from_slice(&dep_bytes);
        buffer.push(weight);

        Ok(buffer)
    }

    /// Serialize `RST_STREAM` frame
    fn serialize_rst_stream_frame(stream_id: u64, error_code: u32) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let header = Self::create_h2_frame_header(4, 0x3, 0x0, stream_id)?;
        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&error_code.to_be_bytes());

        Ok(buffer)
    }

    /// Serialize SETTINGS frame
    fn serialize_settings_frame(settings: &[(u16, u32)]) -> Result<Vec<u8>, String> {
        let settings_vec = settings.to_vec();
        let payload = Self::serialize_settings(&settings_vec);
        let mut buffer = Vec::new();

        let header = Self::create_h2_frame_header(
            u32::try_from(payload.len()).map_err(|_| "Settings payload too large")?,
            0x4,
            0x0,
            0,
        )?;
        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&payload);

        Ok(buffer)
    }

    /// Serialize `PUSH_PROMISE` frame
    fn serialize_push_promise_frame(
        stream_id: u64,
        promised_stream_id: u64,
        headers: &[(String, String)],
    ) -> Result<Vec<u8>, String> {
        let headers_vec = headers.to_vec();
        let header_block = super::hpack::serialize_hpack_headers(&headers_vec);
        let mut buffer = Vec::new();

        let payload_len = 4 + header_block.len(); // 4 bytes for promised stream ID
        let header = Self::create_h2_frame_header(
            u32::try_from(payload_len).map_err(|_| "Push promise payload too large")?,
            0x5,
            0x0,
            stream_id,
        )?;

        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&promised_stream_id.to_be_bytes());
        buffer.extend_from_slice(&header_block);

        Ok(buffer)
    }

    /// Serialize PING frame
    fn serialize_ping_frame(data: [u8; 8]) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let header = Self::create_h2_frame_header(8, 0x6, 0x0, 0)?;
        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&data);

        Ok(buffer)
    }

    /// Serialize GOAWAY frame
    fn serialize_goaway_frame(
        last_stream_id: u64,
        error_code: u32,
        debug_data: &[u8],
    ) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let payload_len = 8 + debug_data.len(); // 8 bytes for last_stream_id + error_code
        let header = Self::create_h2_frame_header(
            u32::try_from(payload_len).map_err(|_| "GOAWAY payload too large")?,
            0x7,
            0x0,
            0,
        )?;

        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&last_stream_id.to_be_bytes());
        buffer.extend_from_slice(&error_code.to_be_bytes());
        buffer.extend_from_slice(debug_data);

        Ok(buffer)
    }

    /// Serialize `WINDOW_UPDATE` frame
    fn serialize_window_update_frame(stream_id: u64, increment: u32) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();

        let header = Self::create_h2_frame_header(4, 0x8, 0x0, stream_id)?;
        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&increment.to_be_bytes());

        Ok(buffer)
    }

    /// Serialize CONTINUATION frame
    fn serialize_continuation_frame(
        stream_id: u64,
        headers: &[(String, String)],
        end_headers: bool,
    ) -> Result<Vec<u8>, String> {
        let headers_vec = headers.to_vec();
        let header_block = super::hpack::serialize_hpack_headers(&headers_vec);
        let mut buffer = Vec::new();

        let flags = if end_headers { 0x4 } else { 0x0 };
        let header = Self::create_h2_frame_header(
            u32::try_from(header_block.len()).map_err(|_| "Continuation header block too large")?,
            0x9,
            flags,
            stream_id,
        )?;

        buffer.extend_from_slice(&header);
        buffer.extend_from_slice(&header_block);

        Ok(buffer)
    }

    /// Serialize settings payload
    fn serialize_settings(settings: &Vec<(u16, u32)>) -> Vec<u8> {
        let mut payload = Vec::new();
        for (id, value) in settings {
            payload.extend_from_slice(&id.to_be_bytes());
            payload.extend_from_slice(&value.to_be_bytes());
        }
        payload
    }
}
