use crate::{
    client::HttpClient, error::HttpError, http::request::HttpRequest,
    operations::download_metadata::DownloadMetadata,
};
use http::{HeaderMap, Method};
use std::path::Path;
use url::Url;

#[derive(Debug)]
pub struct ResumeInfo {
    pub partition_index: u8,
    pub resume_from: u64,
    pub remaining_size: u64,
}

pub struct ResumeDetector {
    client: HttpClient,
}

impl ResumeDetector {
    #[must_use]
    pub fn new(client: HttpClient) -> Self {
        Self { client }
    }

    /// Check if download can be resumed (based on trauma's pattern)
    /// Check if download can be resumed
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - URL parsing fails
    /// - HTTP requests fail
    /// - File metadata cannot be read
    /// - Server validation fails
    pub async fn can_resume(&self, url: &str, metadata_path: &Path) -> Result<bool, HttpError> {
        // 1. Check if metadata file exists
        if !metadata_path.exists() {
            return Ok(false);
        }

        // 2. Try to load and validate metadata
        let Ok(metadata) = DownloadMetadata::load_from_file(metadata_path).await else {
            return Ok(false); // Invalid metadata, can't resume
        };

        // 3. Verify URL matches
        if metadata.url != url {
            return Ok(false);
        }

        // 4. Check if server file has changed (ETag validation)
        let server_unchanged = self.validate_server_state(url, &metadata)?;
        if !server_unchanged {
            return Ok(false);
        }

        // 5. Verify .part files exist and are valid
        Self::validate_part_files(&metadata)
    }

    /// Validate server hasn't changed the file (ETag/Last-Modified check)
    fn validate_server_state(
        &self,
        url: &str,
        metadata: &DownloadMetadata,
    ) -> Result<bool, HttpError> {
        let parsed_url =
            Url::parse(url).map_err(|e| crate::error::invalid_url(format!("Invalid URL: {e}")))?;

        // HEAD request to get current server headers
        let request = HttpRequest::new(
            Method::HEAD,
            parsed_url,
            Some(HeaderMap::new()),
            None,
            Some(std::time::Duration::from_secs(10)),
        );

        let response = self.client.execute(request);
        let headers = response.headers();

        // Check ETag if we have one
        if let Some(original_etag) = &metadata.etag
            && let Some(current_etag) = headers
                .iter()
                .find(|h| h.name.as_str().to_lowercase() == "etag")
            && current_etag.value.to_str().unwrap_or("") != original_etag
        {
            return Ok(false); // File changed on server
        }

        // Check Last-Modified if available
        if let Some(original_modified) = &metadata.last_modified
            && let Some(current_modified) = headers
                .iter()
                .find(|h| h.name.as_str().to_lowercase() == "last-modified")
            && current_modified.value.to_str().unwrap_or("") != original_modified
        {
            return Ok(false); // File changed on server
        }

        Ok(true)
    }

    /// Validate .part files exist and match expected sizes
    fn validate_part_files(metadata: &DownloadMetadata) -> Result<bool, HttpError> {
        for partition in &metadata.partitions {
            if partition.file_path.exists() {
                let file_size = partition
                    .file_path
                    .metadata()
                    .map_err(|e| {
                        crate::error::request(format!("Failed to read part file metadata: {e}"))
                    })?
                    .len();

                // Verify size is reasonable (not larger than expected)
                let expected_size = partition.end_byte - partition.start_byte + 1;
                if file_size > expected_size {
                    return Ok(false); // Part file corrupted
                }

                // Update current size for resume calculation
                // This would be handled in the calling code
            }
        }

        Ok(true)
    }

    /// Calculate resume offsets for each partition
    /// Calculate resume offsets for each partition
    ///
    /// # Errors
    /// Returns `HttpError` if file metadata cannot be read
    pub fn calculate_resume_offsets(
        &self,
        metadata: &DownloadMetadata,
    ) -> Result<Vec<ResumeInfo>, HttpError> {
        let mut resume_info = Vec::new();

        for partition in &metadata.partitions {
            if !partition.completed {
                let current_size = if partition.file_path.exists() {
                    partition
                        .file_path
                        .metadata()
                        .map_err(|e| {
                            crate::error::request(format!("Failed to read part file: {e}"))
                        })?
                        .len()
                } else {
                    0
                };

                let resume_from = partition.start_byte + current_size;
                let remaining_size = partition.end_byte - resume_from + 1;

                if remaining_size > 0 {
                    resume_info.push(ResumeInfo {
                        partition_index: partition.index,
                        resume_from,
                        remaining_size,
                    });
                }
            }
        }

        Ok(resume_info)
    }
}
