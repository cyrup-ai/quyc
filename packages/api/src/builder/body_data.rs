//! String and bytes body data handling with ownership semantics and zero allocation design
//!
//! This module provides the `IntoBodyData` trait system for handling String and bytes
//! body data with automatic content-type detection and ownership-based APIs.

use crate::builder::core::ContentType;
use bytes::Bytes;

/// Core trait for String and bytes body data conversion with ownership semantics
///
/// This trait enables elegant, fluent API for String and bytes body data while
/// maintaining blazing-fast performance through zero allocation where possible.
/// Supports text and binary content types automatically.
pub trait IntoBodyData {
    /// Convert input to body bytes with automatic Content-Type detection
    ///
    /// # Returns
    /// - `(bytes, content_type)` - Successfully encoded body data with appropriate Content-Type
    ///
    /// # Performance
    /// Implementations prioritize zero allocation and inlined fast paths for
    /// optimal performance in high-throughput scenarios.
    fn into_body_data(self) -> (Bytes, ContentType);
}

/// High-performance implementation for string content
impl IntoBodyData for &str {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (
            Bytes::copy_from_slice(self.as_bytes()),
            ContentType::TextPlain,
        )
    }
}

impl IntoBodyData for String {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (Bytes::from(self.into_bytes()), ContentType::TextPlain)
    }
}

/// High-performance implementation for bytes content
impl IntoBodyData for Bytes {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (self, ContentType::ApplicationOctetStream)
    }
}

impl IntoBodyData for Vec<u8> {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (Bytes::from(self), ContentType::ApplicationOctetStream)
    }
}

impl IntoBodyData for &[u8] {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (
            Bytes::copy_from_slice(self),
            ContentType::ApplicationOctetStream,
        )
    }
}

/// Unit type implementation for empty body support
impl IntoBodyData for () {
    #[inline]
    fn into_body_data(self) -> (Bytes, ContentType) {
        (Bytes::new(), ContentType::ApplicationOctetStream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_string_body_data() {
        let (bytes, content_type) = "hello world".into_body_data();
        assert_eq!(content_type, ContentType::TextPlain);
        assert_eq!(bytes.len(), 11);
    }

    #[test]
    fn test_bytes_body_data() {
        let data = vec![1, 2, 3, 4];
        let (bytes, content_type) = data.into_body_data();
        assert_eq!(content_type, ContentType::ApplicationOctetStream);
        assert_eq!(bytes.len(), 4);
    }

    #[test]
    fn test_string_owned_body_data() {
        let data = "hello world".to_string();
        let (bytes, content_type) = data.into_body_data();
        assert_eq!(content_type, ContentType::TextPlain);
        assert_eq!(bytes.len(), 11);
    }

    #[test]
    fn test_bytes_slice_body_data() {
        let data: &[u8] = &[1, 2, 3, 4];
        let (bytes, content_type) = data.into_body_data();
        assert_eq!(content_type, ContentType::ApplicationOctetStream);
        assert_eq!(bytes.len(), 4);
    }
}
