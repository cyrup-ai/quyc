//! Path resolution utilities for secure download operations
//!
//! This module provides intelligent path resolution with security validation
//! to prevent directory traversal attacks and support Content-Disposition headers.

use crate::http::response::HttpHeader;
use std::path::PathBuf;
use url::Url;

/// Path resolver for secure filename and directory resolution
pub struct PathResolver {
    base_directory: Option<PathBuf>,
    fallback_directory: PathBuf,
}

impl PathResolver {
    /// Create a new path resolver with default fallback to system temp directory
    #[must_use]
    pub fn new() -> Self {
        Self {
            base_directory: None,
            fallback_directory: std::env::temp_dir(),
        }
    }

    /// Set a specific base directory for downloads
    #[must_use]
    pub fn with_base_directory(mut self, dir: PathBuf) -> Self {
        self.base_directory = Some(dir);
        self
    }

    /// Extract filename from URL with security validation
    ///
    /// # Errors
    /// Returns `PathResolutionError` if URL is invalid, has no path, or filename is unsafe
    pub fn resolve_filename_from_url(&self, url: &str) -> Result<String, PathResolutionError> {
        let parsed_url =
            Url::parse(url).map_err(|e| PathResolutionError::InvalidUrl(e.to_string()))?;

        // Extract filename from URL path
        let mut path_segments = parsed_url
            .path_segments()
            .ok_or(PathResolutionError::NoPath)?;

        let filename = path_segments
            .next_back()
            .filter(|segment| !segment.is_empty())
            .map_or_else(|| "download".to_string(), std::string::ToString::to_string);

        // Sanitize filename
        Self::sanitize_filename(&filename)
    }

    /// Parse Content-Disposition header for filename
    ///
    /// Returns filename if found in Content-Disposition header, None otherwise
    pub fn extract_filename_from_headers(&self, headers: &[HttpHeader]) -> Option<String> {
        for header in headers {
            if header.name.as_str().to_lowercase() == "content-disposition"
                && let Ok(value_str) = header.value.to_str()
            {
                return Self::parse_content_disposition_filename(value_str);
            }
        }
        None
    }

    /// Parse Content-Disposition header according to RFC 6266
    fn parse_content_disposition_filename(header_value: &str) -> Option<String> {
        // RFC 6266: Content-Disposition: attachment; filename="file.txt"
        // RFC 6266: Content-Disposition: attachment; filename*=UTF-8''%E2%82%AC%20rates

        for part in header_value.split(';') {
            let part = part.trim();

            // Handle filename parameter
            if let Some(filename) = part.strip_prefix("filename=") {
                let filename = filename.trim_matches('"').trim_matches('\'');
                return Some(
                    Self::sanitize_filename(filename).unwrap_or_else(|_| "download".to_string()),
                );
            }

            // Handle RFC 5987 filename* parameter (encoded)
            if let Some(encoded_part) = part.strip_prefix("filename*=") {
                // For now, basic support - full RFC 5987 implementation would be more complex
                if let Some(decoded) = Self::decode_rfc5987_filename(encoded_part) {
                    return Some(
                        Self::sanitize_filename(&decoded)
                            .unwrap_or_else(|_| "download".to_string()),
                    );
                }
            }
        }

        None
    }

    /// Basic RFC 5987 filename decoding (UTF-8 only)
    fn decode_rfc5987_filename(encoded: &str) -> Option<String> {
        // Basic implementation for UTF-8''encoded_filename pattern
        if let Some(encoded_part) = encoded.strip_prefix("UTF-8''") {
            urlencoding::decode(encoded_part)
                .ok()
                .map(|s| s.to_string())
        } else {
            None
        }
    }

    /// Sanitize filename to prevent directory traversal and other security issues
    ///
    /// # Errors  
    /// Returns `PathResolutionError` if filename contains dangerous patterns
    fn sanitize_filename(filename: &str) -> Result<String, PathResolutionError> {
        // Prevent directory traversal
        if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
            return Err(PathResolutionError::UnsafeFilename(filename.to_string()));
        }

        // Remove dangerous characters
        let sanitized: String = filename
            .chars()
            .filter(|&c| c != '\0' && c != '\x1f' && c.is_ascii_graphic())
            .collect();

        if sanitized.is_empty() {
            return Err(PathResolutionError::EmptyFilename);
        }

        Ok(sanitized)
    }

    /// Resolve full download path from filename
    #[must_use]
    pub fn resolve_download_path(&self, filename: &str) -> PathBuf {
        let base_dir = self
            .base_directory
            .as_ref()
            .unwrap_or(&self.fallback_directory);

        base_dir.join(filename)
    }
}

impl Default for PathResolver {
    fn default() -> Self {
        Self::new()
    }
}

/// Path resolution error types
#[derive(Debug, thiserror::Error)]
pub enum PathResolutionError {
    /// URL parsing failed
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
    /// URL has no path segments
    #[error("URL has no path")]
    NoPath,
    /// Filename contains unsafe characters or patterns
    #[error("Unsafe filename: {0}")]
    UnsafeFilename(String),
    /// Filename is empty after sanitization
    #[error("Empty filename")]
    EmptyFilename,
}
