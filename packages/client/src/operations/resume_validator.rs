//! Resume capability validation for partitioned downloads
//!
//! Validates if server supports resume by checking `ETag` and Last-Modified headers
//! to prevent corrupt resumes when file has changed server-side.

use std::time::{Duration, SystemTime};
use http::HeaderMap;
use crate::{
    client::HttpClient,
    error::HttpError,
    http::request::HttpRequest,
    operations::download_metadata::DownloadMetadata,
};

/// Result of resume validation check
#[derive(Debug, Clone)]
pub enum ResumeValidationResult {
    /// Resume is safe - server file hasn't changed
    Valid,
    /// Resume is unsafe - server file has changed
    Invalid {
        reason: ResumeInvalidReason,
        recommended_action: ResumeAction,
    },
    /// Cannot determine - insufficient information
    Unknown {
        reason: String,
        recommended_action: ResumeAction,
    },
}

/// Reasons why resume validation failed
#[derive(Debug, Clone)]
pub enum ResumeInvalidReason {
    /// `ETag` has changed
    ETagMismatch {
        expected: String,
        actual: String,
    },
    /// Last-Modified date has changed
    LastModifiedChanged {
        expected: SystemTime,
        actual: SystemTime,
    },
    /// Content-Length has changed
    ContentLengthChanged {
        expected: u64,
        actual: u64,
    },
    /// Server no longer supports the file
    FileNotFound,
    /// Server error during validation
    ServerError {
        status: u16,
        message: String,
    },
}

/// Recommended action after validation
#[derive(Debug, Clone)]
pub enum ResumeAction {
    /// Safe to resume download
    Resume,
    /// Start fresh download
    StartFresh,
    /// Retry validation later
    RetryValidation,
    /// Fallback to single stream
    FallbackSingle,
}

/// Resume validator for checking server-side file consistency
pub struct ResumeValidator {
    client: HttpClient,
}

impl ResumeValidator {
    /// Create new resume validator
    #[must_use] 
    pub fn new(client: HttpClient) -> Self {
        Self { client }
    }
    
    /// Validate if resume is safe for the given download metadata
    /// Validate if download can be resumed
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - URL parsing fails
    /// - HTTP requests fail
    /// - Network connectivity issues occur
    pub fn validate_resume_capability(
        &self, 
        metadata: &DownloadMetadata
    ) -> Result<ResumeValidationResult, HttpError> {
        // Perform HEAD request to get current server headers
        let current_headers = match self.get_current_server_headers(&metadata.url) {
            Ok(headers) => headers,
            Err(e) => {
                return Ok(ResumeValidationResult::Unknown {
                    reason: format!("Failed to get server headers: {e}"),
                    recommended_action: ResumeAction::RetryValidation,
                });
            }
        };
        
        // Check ETag consistency (primary validation)
        if let Some(original_etag) = &metadata.etag
            && let Some(validation_result) = Self::validate_etag(original_etag, &current_headers)
                && !matches!(validation_result, ResumeValidationResult::Valid) {
                    return Ok(validation_result);
                }
        
        // Check Last-Modified consistency (secondary validation)
        if let Some(original_last_modified) = &metadata.last_modified {
            // Parse the stored Last-Modified string into SystemTime
            if let Ok(original_time) = httpdate::parse_http_date(original_last_modified)
                && let Some(validation_result) = Self::validate_last_modified(original_time, &current_headers)
                    && !matches!(validation_result, ResumeValidationResult::Valid) {
                        return Ok(validation_result);
                    }
        }
        
        // Check Content-Length consistency (tertiary validation)
        if let Some(validation_result) = Self::validate_content_length(metadata.total_size, &current_headers)
            && !matches!(validation_result, ResumeValidationResult::Valid) {
                return Ok(validation_result);
            }
        
        // All validations passed or were inconclusive
        Ok(ResumeValidationResult::Valid)
    }
    
    /// Get current server headers using HEAD request
    fn get_current_server_headers(&self, url: &str) -> Result<HeaderMap, HttpError> {
        // Parse URL for HEAD request
        let parsed_url = url::Url::parse(url)
            .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

        // Create HEAD request with appropriate timeout
        let request = HttpRequest::new(
            http::Method::HEAD,
            parsed_url,
            Some(HeaderMap::new()),
            None,
            Some(Duration::from_secs(15)), // Longer timeout for validation
        );

        // Execute HEAD request
        let response = self.client.execute(request);
        
        // Check response status
        match response.status() {
            200..=299 => {
                // Convert Vec<HttpHeader> to HeaderMap
                let mut header_map = HeaderMap::new();
                for header in response.headers() {
                    header_map.insert(header.name.clone(), header.value.clone());
                }
                Ok(header_map)
            }
            404 => Err(crate::error::request("File not found on server".to_string())),
            status => Err(crate::error::request(format!("Server error during validation: {status}"))),
        }
    }
    
    /// Validate `ETag` consistency
    fn validate_etag(original_etag: &str, current_headers: &HeaderMap) -> Option<ResumeValidationResult> {
        // Extract current ETag from headers
        let current_etag = current_headers.iter()
            .find(|header| header.0.as_str().to_lowercase() == "etag")
            .and_then(|header| header.1.to_str().ok())?;
        
        // Normalize ETags (remove quotes if present)
        let normalized_original = Self::normalize_etag(original_etag);
        let normalized_current = Self::normalize_etag(current_etag);
        
        if normalized_original == normalized_current {
            Some(ResumeValidationResult::Valid)
        } else {
            Some(ResumeValidationResult::Invalid {
                reason: ResumeInvalidReason::ETagMismatch {
                    expected: original_etag.to_string(),
                    actual: current_etag.to_string(),
                },
                recommended_action: ResumeAction::StartFresh,
            })
        }
    }
    
    /// Validate Last-Modified consistency
    fn validate_last_modified(original_time: SystemTime, current_headers: &HeaderMap) -> Option<ResumeValidationResult> {
        // Extract current Last-Modified from headers
        let last_modified_str = current_headers.iter()
            .find(|header| header.0.as_str().to_lowercase() == "last-modified")
            .and_then(|header| header.1.to_str().ok())?;
        
        // Parse Last-Modified header (RFC 2822 format)
        let Ok(current_time) = httpdate::parse_http_date(last_modified_str) else {
            return Some(ResumeValidationResult::Unknown {
                reason: "Invalid Last-Modified header format".to_string(),
                recommended_action: ResumeAction::RetryValidation,
            });
        };
        
        // Allow small time differences (up to 2 seconds) for clock skew
        let time_diff = current_time.duration_since(original_time)
            .or_else(|_| original_time.duration_since(current_time))
            .unwrap_or(Duration::from_secs(0));
        
        if time_diff > Duration::from_secs(2) {
            Some(ResumeValidationResult::Invalid {
                reason: ResumeInvalidReason::LastModifiedChanged {
                    expected: original_time,
                    actual: current_time,
                },
                recommended_action: ResumeAction::StartFresh,
            })
        } else {
            Some(ResumeValidationResult::Valid)
        }
    }
    
    /// Validate Content-Length consistency
    fn validate_content_length(original_size: u64, current_headers: &HeaderMap) -> Option<ResumeValidationResult> {
        // Extract current Content-Length from headers
        let content_length_str = current_headers.iter()
            .find(|header| header.0.as_str().to_lowercase() == "content-length")
            .and_then(|header| header.1.to_str().ok())?;
        
        let Ok(current_size) = content_length_str.parse::<u64>() else {
            return Some(ResumeValidationResult::Unknown {
                reason: "Invalid Content-Length header".to_string(),
                recommended_action: ResumeAction::RetryValidation,
            });
        };
        
        if current_size == original_size {
            Some(ResumeValidationResult::Valid)
        } else {
            Some(ResumeValidationResult::Invalid {
                reason: ResumeInvalidReason::ContentLengthChanged {
                    expected: original_size,
                    actual: current_size,
                },
                recommended_action: ResumeAction::StartFresh,
            })
        }
    }
    
    /// Normalize `ETag` by removing quotes and whitespace
    fn normalize_etag(etag: &str) -> String {
        etag.trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_lowercase()
    }
    
    /// Validate individual partition resume capability
    /// Validate individual partition resume capability
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - URL parsing fails
    /// - HTTP requests fail
    /// - Header creation fails
    pub fn validate_partition_resume(
        &self,
        url: &str,
        partition_start: u64,
        partition_end: u64,
        original_etag: Option<&str>,
    ) -> Result<ResumeValidationResult, HttpError> {
        // Create Range request for first few bytes of partition
        let test_range_end = (partition_start + 1023).min(partition_end);
        
        let parsed_url = url::Url::parse(url)
            .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;
        
        let mut headers = HeaderMap::new();
        let range_value = http::HeaderValue::from_str(&format!("bytes={partition_start}-{test_range_end}"))
            .map_err(|e| crate::error::request(format!("Invalid range header: {e}")))?;
        headers.insert(http::header::RANGE, range_value);
        
        // Add If-Match header if ETag is available
        if let Some(etag) = original_etag {
            let if_match_value = http::HeaderValue::from_str(etag)
                .map_err(|e| crate::error::request(format!("Invalid ETag for If-Match: {e}")))?;
            headers.insert(http::header::IF_MATCH, if_match_value);
        }
        
        let request = HttpRequest::new(
            http::Method::GET,
            parsed_url,
            Some(headers),
            None,
            Some(Duration::from_secs(10)),
        );
        
        // Execute Range request with conditional headers
        let response = self.client.execute(request);
        
        match response.status() {
            206 => {
                // Partial content - validate ETag consistency
                if let Some(original_etag) = original_etag {
                    // Convert Vec<HttpHeader> to HeaderMap for validation
                let mut header_map = HeaderMap::new();
                for header in response.headers() {
                    header_map.insert(header.name.clone(), header.value.clone());
                }
                
                if let Some(validation_result) = Self::validate_etag(original_etag, &header_map) {
                        return Ok(validation_result);
                    }
                }
                Ok(ResumeValidationResult::Valid)
            },
            412 => {
                // Precondition Failed - ETag mismatch
                Ok(ResumeValidationResult::Invalid {
                    reason: ResumeInvalidReason::ETagMismatch {
                        expected: original_etag.unwrap_or("unknown").to_string(),
                        actual: "changed".to_string(),
                    },
                    recommended_action: ResumeAction::StartFresh,
                })
            },
            404 => {
                Ok(ResumeValidationResult::Invalid {
                    reason: ResumeInvalidReason::FileNotFound,
                    recommended_action: ResumeAction::StartFresh,
                })
            },
            status => {
                Ok(ResumeValidationResult::Unknown {
                    reason: format!("Unexpected status code: {status}"),
                    recommended_action: ResumeAction::RetryValidation,
                })
            }
        }
    }


}

/// Convenience function for validating resume capability
///
/// # Errors
/// Returns `HttpError` if validation requests fail
pub fn validate_resume_capability(
    client: &HttpClient,
    metadata: &DownloadMetadata,
) -> Result<ResumeValidationResult, HttpError> {
    let validator = ResumeValidator::new(client.clone());
    validator.validate_resume_capability(metadata)
}

/// Quick check if download can be safely resumed
///
/// # Errors
/// Returns `HttpError` if validation requests fail
pub fn can_resume_download(
    client: &HttpClient,
    metadata: &DownloadMetadata,
) -> Result<bool, HttpError> {
    let result = validate_resume_capability(client, metadata)?;
    Ok(matches!(result, ResumeValidationResult::Valid))
}

/// Check if partition can be safely resumed
///
/// # Errors
/// Returns `HttpError` if validation requests fail
pub fn can_resume_partition(
    client: &HttpClient,
    url: &str,
    partition_start: u64,
    partition_end: u64,
    original_etag: Option<&str>,
) -> Result<bool, HttpError> {
    let validator = ResumeValidator::new(client.clone());
    let result = validator.validate_partition_resume(url, partition_start, partition_end, original_etag)?;
    Ok(matches!(result, ResumeValidationResult::Valid))
}

impl ResumeValidationResult {
    /// Check if resume is safe
    #[must_use] 
    pub fn is_valid(&self) -> bool {
        matches!(self, ResumeValidationResult::Valid)
    }
    
    /// Get recommended action
    #[must_use] 
    pub fn recommended_action(&self) -> ResumeAction {
        match self {
            ResumeValidationResult::Valid => ResumeAction::Resume,
            ResumeValidationResult::Invalid { recommended_action, .. } | 
            ResumeValidationResult::Unknown { recommended_action, .. } => recommended_action.clone(),
        }
    }
    
    /// Get human-readable description
    #[must_use] 
    pub fn description(&self) -> String {
        match self {
            ResumeValidationResult::Valid => "Resume validation passed".to_string(),
            ResumeValidationResult::Invalid { reason, .. } => {
                match reason {
                    ResumeInvalidReason::ETagMismatch { expected, actual } => {
                        format!("ETag mismatch: expected '{expected}', got '{actual}'")
                    },
                    ResumeInvalidReason::LastModifiedChanged { expected, actual } => {
                        format!("File modification time changed: expected {expected:?}, got {actual:?}")
                    },
                    ResumeInvalidReason::ContentLengthChanged { expected, actual } => {
                        format!("File size changed: expected {expected} bytes, got {actual} bytes")
                    },
                    ResumeInvalidReason::FileNotFound => "File not found on server".to_string(),
                    ResumeInvalidReason::ServerError { status, message } => {
                        format!("Server error {status}: {message}")
                    },
                }
            },
            ResumeValidationResult::Unknown { reason, .. } => {
                format!("Resume validation inconclusive: {reason}")
            },
        }
    }
}