use crate::error::HttpError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tokio::fs;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DownloadMetadata {
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub total_size: u64,
    pub partitions: Vec<PartitionInfo>,
    pub created_at: SystemTime,
    pub updated_at: SystemTime,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PartitionInfo {
    pub index: u8,
    pub start_byte: u64,
    pub end_byte: u64,
    pub completed: bool,
    pub file_path: PathBuf,
    pub current_size: u64,
    pub checksum: Option<String>, // For integrity verification
}

impl DownloadMetadata {
    #[must_use]
    pub fn new(
        url: String,
        total_size: u64,
        partitions: Vec<PartitionInfo>,
        etag: Option<String>,
        last_modified: Option<String>,
    ) -> Self {
        let now = SystemTime::now();
        Self {
            url,
            etag,
            last_modified,
            total_size,
            partitions,
            created_at: now,
            updated_at: now,
        }
    }

    /// Save metadata to JSON file (based on `serde_json` pattern from trauma)
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - JSON serialization fails
    /// - File write operation fails due to permissions or disk space
    pub async fn save_to_file(&self, path: &Path) -> Result<(), HttpError> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| crate::error::request(format!("Serialization error: {e}")))?;

        fs::write(path, json)
            .await
            .map_err(|e| crate::error::request(format!("Failed to write metadata: {e}")))?;

        Ok(())
    }

    /// Save metadata to JSON file using blocking I/O (safe for `spawn_task` context)
    ///
    /// This method is designed for use within ystream `spawn_task` contexts where
    /// async operations can deadlock. Uses `std::fs` for blocking I/O operations.
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - JSON serialization fails
    /// - File write operation fails due to permissions or disk space
    pub fn save_to_file_blocking(&self, path: &Path) -> Result<(), HttpError> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| crate::error::request(format!("Serialization error: {e}")))?;

        std::fs::write(path, json)
            .map_err(|e| crate::error::request(format!("Failed to write metadata: {e}")))?;

        Ok(())
    }

    /// Load metadata from JSON file with validation
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Metadata file does not exist
    /// - File read operation fails due to permissions
    /// - JSON deserialization fails due to invalid format
    /// - Metadata is stale (older than 24 hours)
    pub async fn load_from_file(path: &Path) -> Result<Self, HttpError> {
        if !path.exists() {
            return Err(crate::error::request("Metadata file not found".to_string()));
        }

        let content = fs::read_to_string(path)
            .await
            .map_err(|e| crate::error::request(format!("Failed to read metadata: {e}")))?;

        let metadata: DownloadMetadata = serde_json::from_str(&content)
            .map_err(|e| crate::error::decode(format!("Invalid metadata format: {e}")))?;

        // Validate metadata isn't too stale (24 hours)
        if let Ok(elapsed) = metadata.created_at.elapsed()
            && elapsed.as_secs() > 86400
        {
            return Err(crate::error::request(
                "Metadata is stale (> 24 hours)".to_string(),
            ));
        }

        Ok(metadata)
    }

    /// Update partition completion status
    pub fn mark_partition_complete(&mut self, partition_index: u8, final_size: u64) {
        if let Some(partition) = self
            .partitions
            .iter_mut()
            .find(|p| p.index == partition_index)
        {
            partition.completed = true;
            partition.current_size = final_size;
            self.updated_at = SystemTime::now();
        }
    }

    /// Check if all partitions are complete
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.partitions.iter().all(|p| p.completed)
    }

    /// Get completion percentage (0.0 to 1.0)
    #[must_use]
    pub fn completion_percentage(&self) -> f64 {
        let completed_size: u64 = self.partitions.iter().map(|p| p.current_size).sum();

        // Precision loss is acceptable for progress percentage calculations
        // f64 mantissa (52 bits) provides sufficient precision for download progress
        #[allow(clippy::cast_precision_loss)]
        let completed_f64 = completed_size as f64;
        #[allow(clippy::cast_precision_loss)]
        let total_f64 = self.total_size as f64;

        completed_f64 / total_f64
    }
}
