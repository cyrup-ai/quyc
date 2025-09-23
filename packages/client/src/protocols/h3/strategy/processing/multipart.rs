//! Multipart form data handling for HTTP/3 requests
//!
//! This module handles multipart form body preparation with security limits
//! and proper memory management to prevent exhaustion attacks.

use crate::crypto::random::generate_boundary;
use crate::http::response::HttpBodyChunk;
use ystream::AsyncStreamSender;

/// Builder for multipart form data
pub(super) struct MultipartBuilder;

impl MultipartBuilder {
    /// Prepare multipart form body with security limits
    pub(super) fn prepare_multipart_body(
        fields: Vec<crate::http::request::MultipartField>,
        body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) -> Vec<u8> {
        const MAX_MULTIPART_SIZE: usize = 100 * 1024 * 1024; // 100MB hard limit

        let boundary = generate_boundary();
        let mut body = Vec::new();

        for field in fields {
            // Pre-calculate sizes to prevent memory exhaustion attacks
            let boundary_sep = format!("--{boundary}\r\n");
            let boundary_sep_bytes = boundary_sep.as_bytes();

            // SECURITY: Check size before allocation
            if body.len() + boundary_sep_bytes.len() > MAX_MULTIPART_SIZE {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    current_size = body.len(),
                    attempted_add = boundary_sep_bytes.len(),
                    limit = MAX_MULTIPART_SIZE,
                    "Multipart request exceeds memory safety limit - rejecting"
                );
                break; // Stop processing to prevent memory exhaustion
            }

            // Add boundary separator
            body.extend_from_slice(boundary_sep_bytes);

            // Add headers based on field type
            Self::add_multipart_field_headers(&mut body, &field, MAX_MULTIPART_SIZE, body_tx);

            // Add field value with size checking
            Self::add_multipart_field_value(&mut body, &field, MAX_MULTIPART_SIZE, body_tx);

            // SECURITY: Check size before adding CRLF
            if body.len() + 2 > MAX_MULTIPART_SIZE {
                tracing::error!(
                    target: "quyc::protocols::h3",
                    current_size = body.len(),
                    limit = MAX_MULTIPART_SIZE,
                    "Multipart CRLF would exceed memory safety limit - truncating"
                );
                break;
            }

            body.extend_from_slice(b"\r\n");
        }

        // Add final boundary with size checking
        let final_boundary = format!("--{boundary}--\r\n");
        if body.len() + final_boundary.len() <= MAX_MULTIPART_SIZE {
            body.extend_from_slice(final_boundary.as_bytes());
        } else {
            tracing::warn!(
                target: "quyc::protocols::h3",
                current_size = body.len(),
                final_boundary_size = final_boundary.len(),
                limit = MAX_MULTIPART_SIZE,
                "Final multipart boundary would exceed limit - sending truncated body"
            );
        }

        body
    }

    /// Add multipart field headers with size checking
    fn add_multipart_field_headers(
        body: &mut Vec<u8>,
        field: &crate::http::request::MultipartField,
        max_size: usize,
        _body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) {
        match (&field.filename, &field.content_type) {
            (Some(filename), Some(content_type)) => {
                let header1 = format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                    field.name, filename
                );
                let header2 = format!("Content-Type: {content_type}\r\n\r\n");

                if body.len() + header1.len() + header2.len() <= max_size {
                    body.extend_from_slice(header1.as_bytes());
                    body.extend_from_slice(header2.as_bytes());
                }
            }
            (Some(filename), None) => {
                let header1 = format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                    field.name, filename
                );
                let header2 = b"Content-Type: application/octet-stream\r\n\r\n";

                if body.len() + header1.len() + header2.len() <= max_size {
                    body.extend_from_slice(header1.as_bytes());
                    body.extend_from_slice(header2);
                }
            }
            (None, Some(content_type)) => {
                let header1 = format!(
                    "Content-Disposition: form-data; name=\"{}\"\r\n",
                    field.name
                );
                let header2 = format!("Content-Type: {content_type}\r\n\r\n");

                if body.len() + header1.len() + header2.len() <= max_size {
                    body.extend_from_slice(header1.as_bytes());
                    body.extend_from_slice(header2.as_bytes());
                }
            }
            (None, None) => {
                let header = format!(
                    "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                    field.name
                );

                if body.len() + header.len() <= max_size {
                    body.extend_from_slice(header.as_bytes());
                }
            }
        }
    }

    /// Add multipart field value with size checking
    fn add_multipart_field_value(
        body: &mut Vec<u8>,
        field: &crate::http::request::MultipartField,
        max_size: usize,
        _body_tx: &AsyncStreamSender<HttpBodyChunk>,
    ) {
        match &field.value {
            crate::http::request::MultipartValue::Text(text) => {
                let text_bytes = text.as_bytes();

                if body.len() + text_bytes.len() <= max_size {
                    body.extend_from_slice(text_bytes);
                } else {
                    tracing::error!(
                        target: "quyc::protocols::h3",
                        current_size = body.len(),
                        field_size = text_bytes.len(),
                        limit = max_size,
                        "Multipart field value exceeds memory safety limit - rejecting"
                    );
                }
            }
            crate::http::request::MultipartValue::Bytes(bytes) => {
                if body.len() + bytes.len() <= max_size {
                    body.extend_from_slice(bytes);
                } else {
                    tracing::error!(
                        target: "quyc::protocols::h3",
                        current_size = body.len(),
                        field_size = bytes.len(),
                        limit = max_size,
                        "Multipart field value exceeds memory safety limit - rejecting"
                    );
                }
            }
        }
    }
}
