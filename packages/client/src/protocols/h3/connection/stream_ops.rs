//! HTTP/3 stream operations
//!
//! This module provides HTTP/3 stream functionality, including conversion
//! to ystream `AsyncStream` and stream data handling via channel-based communication.

use ystream::prelude::*;

use super::types::H3Stream;
use crate::prelude::HttpChunk;

impl H3Stream {
    /// Convert to `AsyncStream` for ystream integration
    #[must_use]
    pub fn into_stream(self) -> AsyncStream<HttpChunk, 1024> {
        let stream_id = self.stream_id;
        let response_rx = self.response_rx;

        AsyncStream::<HttpChunk, 1024>::with_channel(move |sender| {
            // Continuously receive chunks from the H3ConnectionManager via channel
            while let Ok(chunk_result) = response_rx.recv() {
                match chunk_result {
                    Ok(chunk) => {
                        let is_end = matches!(chunk, HttpChunk::End);
                        emit!(sender, chunk);
                        if is_end {
                            tracing::debug!(
                                target: "quyc::protocols::h3::stream",
                                stream_id = stream_id,
                                "Stream finished successfully"
                            );
                            break;
                        }
                    }
                    Err(error) => {
                        tracing::error!(
                            target: "quyc::protocols::h3::stream",
                            stream_id = stream_id,
                            error = %error,
                            "Stream error received"
                        );
                        emit!(sender, HttpChunk::Error(error.to_string()));
                        break;
                    }
                }
            }
        })
    }

    /// Get the stream ID
    #[must_use]
    pub fn stream_id(&self) -> u64 {
        self.stream_id
    }
}
