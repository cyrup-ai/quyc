//! Range request capability detection for partitioned downloads
//!
//! Detects if servers support HTTP Range requests (RFC 7233) and concurrent
//! range requests for optimal partitioned download strategy.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::{
    client::HttpClient, error::HttpError, http::request::HttpRequest,
    protocols::intelligence::types::AtomicProtocolSupport,
};
use http::{HeaderMap, StatusCode};

/// Range request capabilities tracking for a specific domain
#[derive(Debug)]
pub struct RangeCapabilities {
    /// Whether server supports Accept-Ranges header
    pub supports_ranges: AtomicProtocolSupport,
    /// Whether server supports concurrent Range requests
    pub supports_concurrent: AtomicProtocolSupport,
    /// Whether Content-Length header is reliable
    pub reliable_content_length: AtomicProtocolSupport,
    /// Last capability check timestamp
    pub last_checked: AtomicU64,
    /// Maximum concurrent connections observed
    pub max_concurrent: AtomicUsize,
    /// Whether detection is currently in progress
    detection_in_progress: AtomicBool,
}

impl RangeCapabilities {
    /// Create new range capabilities tracker
    #[must_use]
    pub fn new() -> Self {
        Self {
            supports_ranges: AtomicProtocolSupport::new(),
            supports_concurrent: AtomicProtocolSupport::new(),
            reliable_content_length: AtomicProtocolSupport::new(),
            last_checked: AtomicU64::new(0),
            max_concurrent: AtomicUsize::new(1),
            detection_in_progress: AtomicBool::new(false),
        }
    }

    /// Test server Range request support using HEAD + small Range test
    /// Detect server Range request capabilities
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - URL parsing fails
    /// - HTTP requests fail
    /// - Network connectivity issues occur
    pub async fn detect_capabilities(client: &HttpClient, url: &str) -> Result<Self, HttpError> {
        let capabilities = Self::new();

        // Mark detection as in progress
        capabilities
            .detection_in_progress
            .store(true, Ordering::Relaxed);

        // 1. HEAD request to check Accept-Ranges header and Content-Length
        match capabilities.check_head_request_support(client, url) {
            Ok(()) => {}
            Err(e) => {
                tracing::warn!("HEAD request failed for {}: {}", url, e);
                capabilities.supports_ranges.mark_not_supported();
                capabilities
                    .detection_in_progress
                    .store(false, Ordering::Relaxed);
                return Ok(capabilities);
            }
        }

        // 2. Small Range request test (bytes=0-1023)
        match Self::test_range_request_support(client, url) {
            Ok(supports) => {
                if supports {
                    capabilities.supports_ranges.mark_supported();

                    // 3. Test concurrent connections if basic ranges work
                    if let Err(e) = capabilities.test_concurrent_support(client, url).await {
                        tracing::warn!("Concurrent Range test failed for {}: {}", url, e);
                        // Still mark as supporting ranges, just not concurrent
                        capabilities.supports_concurrent.mark_not_supported();
                    }
                } else {
                    capabilities.supports_ranges.mark_not_supported();
                    capabilities.supports_concurrent.mark_not_supported();
                }
            }
            Err(e) => {
                tracing::warn!("Range request test failed for {}: {}", url, e);
                capabilities.supports_ranges.mark_not_supported();
                capabilities.supports_concurrent.mark_not_supported();
            }
        }

        // Update timestamp
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or(std::time::Duration::from_secs(0))
            .as_secs();
        capabilities.last_checked.store(now, Ordering::Relaxed);
        capabilities
            .detection_in_progress
            .store(false, Ordering::Relaxed);

        Ok(capabilities)
    }

    /// Check HEAD request support and extract server capabilities
    fn check_head_request_support(&self, client: &HttpClient, url: &str) -> Result<(), HttpError> {
        // Parse URL for HEAD request
        let parsed_url = url::Url::parse(url)
            .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

        // Create HEAD request
        let request = HttpRequest::new(
            http::Method::HEAD,
            parsed_url,
            Some(HeaderMap::new()),
            None,
            Some(std::time::Duration::from_secs(10)),
        );

        // Execute HEAD request
        let response = client.execute(request);
        let headers = response.headers();

        // Check Accept-Ranges header
        for header in &headers {
            let name = header.name.as_str().to_lowercase();
            if name == "accept-ranges" {
                if let Ok(value) = header.value.to_str() {
                    if value.to_lowercase().contains("bytes") {
                        self.supports_ranges.mark_supported();
                        tracing::debug!("Server supports Range requests: {}", url);
                    } else if value.to_lowercase() == "none" {
                        self.supports_ranges.mark_not_supported();
                        tracing::debug!(
                            "Server explicitly doesn't support Range requests: {}",
                            url
                        );
                        return Ok(());
                    }
                }
            } else if name == "content-length" {
                // Server provides content-length, mark as reliable
                self.reliable_content_length.mark_supported();
            }
        }

        Ok(())
    }

    /// Test Range request support with a small byte range
    fn test_range_request_support(client: &HttpClient, url: &str) -> Result<bool, HttpError> {
        // Parse URL
        let parsed_url = url::Url::parse(url)
            .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

        // Create Range request for first 1024 bytes
        let mut headers = HeaderMap::new();
        let range_value = http::HeaderValue::from_static("bytes=0-1023");
        headers.insert(http::header::RANGE, range_value);

        let request = HttpRequest::new(
            http::Method::GET,
            parsed_url,
            Some(headers),
            None,
            Some(std::time::Duration::from_secs(15)),
        );

        // Execute Range request
        let response = client.execute(request);

        // Check for 206 Partial Content response
        if response.status() == StatusCode::PARTIAL_CONTENT {
            tracing::debug!("Server supports partial content requests: {}", url);

            // Verify Content-Range header is present
            let has_content_range = response
                .headers()
                .iter()
                .any(|header| header.name.as_str().to_lowercase() == "content-range");

            if has_content_range {
                return Ok(true);
            }
            tracing::warn!(
                "Server returned 206 but no Content-Range header for: {}",
                url
            );
            return Ok(false);
        }

        // Some servers return 200 even for Range requests
        if response.status() == StatusCode::OK {
            tracing::debug!(
                "Server returned 200 for Range request, checking if partial: {}",
                url
            );

            // Check if Content-Length indicates partial response
            let content_length = response
                .headers()
                .iter()
                .find(|header| header.name.as_str().to_lowercase() == "content-length")
                .and_then(|header| header.value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok());

            if let Some(length) = content_length {
                // If content length is around 1024, it might be honoring the range
                if length <= 1024 {
                    tracing::debug!("Server may support ranges (small content-length): {}", url);
                    return Ok(true);
                }
            }
        }

        tracing::debug!(
            "Server doesn't support Range requests: {} (status: {})",
            url,
            response.status()
        );
        Ok(false)
    }

    /// Test concurrent Range request support
    async fn test_concurrent_support(
        &self,
        client: &HttpClient,
        url: &str,
    ) -> Result<(), HttpError> {
        use std::sync::Arc;
        use tokio::time::timeout;

        let client = Arc::new(client.clone());
        let url = Arc::new(url.to_string());

        // Create 3 concurrent Range requests for different byte ranges
        let concurrent_tests = (0..3)
            .map(|i| {
                let client_clone = Arc::clone(&client);
                let url_clone = Arc::clone(&url);

                async move {
                    let start = i * 1024;
                    let end = start + 1023;

                    // Parse URL
                    let parsed_url = url::Url::parse(&url_clone)
                        .map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

                    // Create Range request
                    let mut headers = HeaderMap::new();
                    let range_value = http::HeaderValue::from_str(&format!("bytes={start}-{end}"))
                        .map_err(|e| crate::error::request(format!("Invalid range header: {e}")))?;
                    headers.insert(http::header::RANGE, range_value);

                    let request = HttpRequest::new(
                        http::Method::GET,
                        parsed_url,
                        Some(headers),
                        None,
                        Some(std::time::Duration::from_secs(10)),
                    );

                    // Execute request
                    let response = client_clone.execute(request);

                    if response.status() == StatusCode::PARTIAL_CONTENT {
                        Ok(())
                    } else {
                        Err(crate::error::request(format!(
                            "Concurrent Range request failed with status: {}",
                            response.status()
                        )))
                    }
                }
            })
            .collect::<Vec<_>>();

        // Execute all concurrent tests with timeout
        let timeout_duration = std::time::Duration::from_secs(30);
        let Ok(results) = timeout(
            timeout_duration,
            futures::future::join_all(concurrent_tests),
        )
        .await
        else {
            tracing::warn!("Concurrent Range test timed out for: {}", url);
            self.supports_concurrent.mark_not_supported();
            return Ok(());
        };

        // Count successful requests
        let success_count = results.iter().filter(|r| r.is_ok()).count();

        if success_count >= 2 {
            self.supports_concurrent.mark_supported();
            self.max_concurrent.store(success_count, Ordering::Relaxed);
            tracing::debug!(
                "Server supports concurrent Range requests: {} (success: {}/3)",
                url,
                success_count
            );
        } else {
            self.supports_concurrent.mark_not_supported();
            tracing::debug!(
                "Server doesn't support concurrent Range requests: {} (success: {}/3)",
                url,
                success_count
            );
        }

        Ok(())
    }

    /// Check if capabilities are stale and need refresh
    pub fn needs_refresh(&self, max_age_seconds: u64) -> bool {
        if self.detection_in_progress.load(Ordering::Relaxed) {
            return false; // Don't refresh if detection is in progress
        }

        let last_checked = self.last_checked.load(Ordering::Relaxed);
        if last_checked == 0 {
            return true; // Never checked
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or(std::time::Duration::from_secs(0))
            .as_secs();

        now.saturating_sub(last_checked) > max_age_seconds
    }

    /// Get whether server supports basic Range requests
    pub fn supports_ranges(&self) -> Option<bool> {
        self.supports_ranges.is_supported()
    }

    /// Get whether server supports concurrent Range requests
    pub fn supports_concurrent_ranges(&self) -> Option<bool> {
        self.supports_concurrent.is_supported()
    }

    /// Get maximum concurrent connections that worked
    pub fn max_concurrent_connections(&self) -> usize {
        self.max_concurrent.load(Ordering::Relaxed)
    }

    /// Check if server provides reliable Content-Length headers
    pub fn has_reliable_content_length(&self) -> Option<bool> {
        self.reliable_content_length.is_supported()
    }
}

impl Default for RangeCapabilities {
    fn default() -> Self {
        Self::new()
    }
}

/// Main function for server Range request support detection
///
/// # Errors
/// Returns `HttpError` if capability detection fails due to network or parsing errors
pub async fn server_supports_ranges(client: &HttpClient, url: &str) -> Result<bool, HttpError> {
    let capabilities = RangeCapabilities::detect_capabilities(client, url).await?;
    Ok(capabilities.supports_ranges().unwrap_or(false))
}

/// Detect full Range capabilities for a server
///
/// # Errors
/// Returns `HttpError` if capability detection fails due to network or parsing errors
pub async fn detect_range_capabilities(
    client: &HttpClient,
    url: &str,
) -> Result<RangeCapabilities, HttpError> {
    RangeCapabilities::detect_capabilities(client, url).await
}

/// Quick check if server supports concurrent Range requests
///
/// # Errors
/// Returns `HttpError` if capability detection fails due to network or parsing errors
pub async fn server_supports_concurrent_ranges(
    client: &HttpClient,
    url: &str,
) -> Result<bool, HttpError> {
    let capabilities = RangeCapabilities::detect_capabilities(client, url).await?;
    Ok(capabilities.supports_concurrent_ranges().unwrap_or(false))
}
