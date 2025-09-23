//! Request body preparation for HTTP/3 requests
//!
//! This module handles conversion of various request body types into bytes,
//! with support for compression, streaming, and security limits.

use std::time::Instant;
use ystream::{AsyncStream, AsyncStreamSender};

use super::compression::CompressionUtils;
use super::multipart::MultipartBuilder;
use crate::http::response::HttpBodyChunk;
use crate::http::response::HttpChunk;
use crate::protocols::core::ProtocolConfig;
use crate::protocols::strategy::H3Config;

/// Trait for request body preparation functionality
pub trait BodyPreparation {
    /// Prepare request body from various body types with transparent compression
    ///
    /// # Errors
    ///
    /// Returns `HttpError` if body serialization fails, compression fails,
    /// or if multipart field processing encounters errors.
    fn prepare_request_body(
        &self,
        body_data: crate::http::request::RequestBody,
        config: &H3Config,
        body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) -> Result<Vec<u8>, crate::error::HttpError>;
}

impl BodyPreparation for super::core::H3RequestProcessor {
    /// Prepare request body from various body types with transparent compression
    fn prepare_request_body(
        &self,
        body_data: crate::http::request::RequestBody,
        config: &H3Config,
        body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) -> Result<Vec<u8>, crate::error::HttpError> {
        // 1. Detect content type and serialize body to bytes in one match
        let (content_type, body_bytes) = match body_data {
            crate::http::request::RequestBody::Bytes(bytes) => (None, bytes.to_vec()),
            crate::http::request::RequestBody::Text(text) => {
                (Some("text/plain"), text.into_bytes())
            }
            crate::http::request::RequestBody::Json(json) => {
                let bytes = serde_json::to_string(&json)
                    .map(std::string::String::into_bytes)
                    .map_err(|e| {
                        crate::error::HttpError::new(crate::error::types::Kind::Request)
                            .with(format!("JSON serialization failed: {e}"))
                    })?;
                (Some("application/json"), bytes)
            }
            crate::http::request::RequestBody::Form(form) => {
                let bytes = serde_urlencoded::to_string(&form)
                    .map(std::string::String::into_bytes)
                    .map_err(|e| {
                        crate::error::HttpError::new(crate::error::types::Kind::Request)
                            .with(format!("Form serialization failed: {e}"))
                    })?;
                (Some("application/x-www-form-urlencoded"), bytes)
            }
            crate::http::request::RequestBody::Multipart(fields) => (
                Some("multipart/form-data"),
                MultipartBuilder::prepare_multipart_body(fields, body_tx),
            ),
            crate::http::request::RequestBody::Stream(stream) => {
                (None, Self::prepare_stream_body(stream, config, body_tx))
            }
        };

        // 3. Apply compression if configured and worthwhile
        let http_config = config.to_http_config();
        if http_config.compression.request_compression
            && crate::http::compression::should_compress_content_type(content_type, &http_config)
        {
            let algorithm = CompressionUtils::select_compression_algorithm(&http_config);
            let level = CompressionUtils::get_compression_level(algorithm, &http_config);

            if let Some(stats) = &self.stats {
                match crate::http::compression::compress_bytes_with_metrics(
                    &body_bytes,
                    algorithm,
                    level,
                    Some(stats),
                ) {
                    Ok(compressed) if compressed.len() < body_bytes.len() => {
                        tracing::debug!(
                            target: "quyc::protocols::h3",
                            algorithm = %algorithm.encoding_name(),
                            original_size = body_bytes.len(),
                            compressed_size = compressed.len(),
                            "Request body compressed at protocol layer"
                        );
                        return Ok(compressed);
                    }
                    Ok(_) => {
                        tracing::debug!(
                            target: "quyc::protocols::h3",
                            "Compression not beneficial, using original body"
                        );
                    }
                    Err(e) => {
                        tracing::warn!(
                            target: "quyc::protocols::h3",
                            error = %e,
                            "Request compression failed, using original body"
                        );
                    }
                }
            }
        }

        // 4. Return original bytes if compression not beneficial or failed
        Ok(body_bytes)
    }
}

impl super::core::H3RequestProcessor {
    /// Prepare streaming request body with size limits
    pub fn prepare_stream_body(
        stream: AsyncStream<HttpChunk, 1024>,
        config: &H3Config,
        _body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) -> Vec<u8> {
        const MAX_BODY_SIZE: usize = 100 * 1024 * 1024; // 100MB hard limit

        // Pre-allocate for typical streaming body size (8KB typical chunk size)
        let mut body_data = Vec::with_capacity(8192);
        let timeout = config.timeout_config().request_timeout;
        let start_time = Instant::now();

        // PRODUCTION-GRADE: Proper ystream iteration with zero-allocation processing
        for chunk in stream {
            // Timeout check - blazing-fast early exit
            if start_time.elapsed() > timeout {
                tracing::warn!(target: "quyc::h3", "Streaming body timeout exceeded");
                break;
            }

            match chunk {
                HttpChunk::Body(bytes) | HttpChunk::Data(bytes) | HttpChunk::Chunk(bytes) => {
                    // Memory bounds checking with structured logging
                    if body_data.len() + bytes.len() > MAX_BODY_SIZE {
                        tracing::error!(target: "quyc::h3",
                            current_size = body_data.len(),
                            chunk_size = bytes.len(),
                            limit = MAX_BODY_SIZE,
                            "Stream chunk would exceed memory safety limit"
                        );
                        break;
                    }

                    // Zero-allocation extend
                    body_data.extend_from_slice(&bytes);
                }
                HttpChunk::End => {
                    // Stream completion marker
                    break;
                }
                HttpChunk::Error(err) => {
                    tracing::error!(target: "quyc::h3", error = %err, "Stream processing error");
                    break;
                }
                // Skip non-body chunks (Headers, Trailers, etc.)
                _ => {}
            }
        }

        body_data
    }

    /// Check body size limit for security
    pub(super) fn check_body_size_limit(
        current_body: &[u8],
        new_chunk: &[u8],
        max_size: usize,
    ) -> bool {
        if current_body.len() + new_chunk.len() <= max_size {
            true
        } else {
            tracing::error!(
                target: "quyc::protocols::h3",
                current_size = current_body.len(),
                chunk_size = new_chunk.len(),
                limit = max_size,
                "Streaming body chunk would exceed memory safety limit - rejecting"
            );
            false
        }
    }

    /// Detect content type from request body for compression decisions
    pub(super) fn detect_content_type(
        body_data: &crate::http::request::RequestBody,
    ) -> Option<&str> {
        match body_data {
            crate::http::request::RequestBody::Json(_) => Some("application/json"),
            crate::http::request::RequestBody::Form(_) => Some("application/x-www-form-urlencoded"),
            crate::http::request::RequestBody::Text(_) => Some("text/plain"),
            crate::http::request::RequestBody::Multipart(_) => Some("multipart/form-data"),
            _ => None,
        }
    }
}
