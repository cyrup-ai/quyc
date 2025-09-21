//! Streaming File Assembler - Real-time assembly during partition downloads

use std::sync::Arc;
use tokio::sync::Mutex;
use std::path::{Path, PathBuf};
use std::time::Duration;
use dashmap::DashMap;
use tokio::fs::File;
use tokio::io::{AsyncSeekExt, AsyncWriteExt, SeekFrom};
use bytes::Bytes;

use crate::{
    error::HttpError,
    operations::partition_manager::ByteRange,
};

/// Partition state tracking for concurrent writes
#[derive(Debug, Clone)]
pub struct PartitionState {
    pub partition_id: u8,
    pub range: ByteRange,
    pub bytes_written: u64,
    pub completed: bool,
}

/// Streaming assembler that writes partition data to correct file positions during download
/// 
/// Uses Arc<Mutex<File>> for concurrent access and `DashMap` for lock-free state tracking.
/// Assembles file in real-time as partitions are downloaded concurrently.
pub struct StreamingAssembler {
    /// Shared file handle for concurrent writes
    file_handle: Arc<Mutex<File>>,
    
    /// Concurrent partition state tracking
    partition_states: DashMap<u8, PartitionState>,
    
    /// Target file path for final atomic rename
    target_path: PathBuf,
    
    /// Temporary .download file path
    temp_path: PathBuf,
    
    /// Total expected file size (if known)
    total_size: Option<u64>,
}

impl StreamingAssembler {
    /// Create new streaming assembler with temp .download file
    /// Create a new streaming assembler
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Temp file creation fails
    /// - File pre-allocation fails
    /// - File system permissions are insufficient
    pub async fn new(
        target_path: impl AsRef<Path>, 
        total_size: Option<u64>
    ) -> Result<Self, HttpError> {
        let target_path = target_path.as_ref().to_path_buf();
        let temp_path = target_path.with_extension("download");
        
        // Create temp file
        let file = File::create(&temp_path).await
            .map_err(|e| crate::error::request(format!("Failed to create temp file: {e}")))?;
        
        // Pre-allocate file space if content-length known
        if let Some(size) = total_size {
            file.set_len(size).await
                .map_err(|e| crate::error::request(format!("Failed to pre-allocate file: {e}")))?;
        }
        
        Ok(Self {
            file_handle: Arc::new(Mutex::new(file)),
            partition_states: DashMap::new(),
            target_path,
            temp_path,
            total_size,
        })
    }
    
    /// Register a partition for tracking
    pub fn register_partition(&self, partition_id: u8, range: ByteRange) {
        let state = PartitionState {
            partition_id,
            range,
            bytes_written: 0,
            completed: false,
        };
        self.partition_states.insert(partition_id, state);
    }    
    /// Write data chunk to correct file position
    /// 
    /// Calculates global offset from `partition_id` and local offset,
    /// seeks to position, and writes data immediately without buffering.
    /// Write data chunk to correct file position
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Partition is not registered
    /// - Write exceeds partition bounds
    /// - File lock timeout occurs
    /// - File seek or write operations fail
    pub async fn write_chunk(
        &self, 
        partition_id: u8, 
        local_offset: u64, 
        data: Bytes
    ) -> Result<(), HttpError> {
        // Get partition state
        let mut partition_state = self.partition_states.get_mut(&partition_id)
            .ok_or_else(|| crate::error::request(format!("Partition {partition_id} not registered")))?;
        
        // Calculate global file offset
        let global_offset = partition_state.range.start + local_offset;
        
        // Verify write is within partition bounds
        let end_offset = global_offset + data.len() as u64;
        if end_offset > partition_state.range.end + 1 {
            return Err(crate::error::request(format!(
                "Write exceeds partition bounds: {} > {}", 
                end_offset, 
                partition_state.range.end + 1
            )));
        }
        
        // Acquire file lock and write data with timeout
        {
            let mut file = tokio::time::timeout(
                Duration::from_secs(5),
                self.file_handle.lock()
            ).await
                .map_err(|_| crate::error::request("File lock timeout".to_string()))?;
            
            // Seek to position
            file.seek(SeekFrom::Start(global_offset)).await
                .map_err(|e| crate::error::request(format!("Failed to seek to position {global_offset}: {e}")))?;
            
            // Write data immediately (no buffering)
            file.write_all(&data).await
                .map_err(|e| crate::error::request(format!("Failed to write data: {e}")))?;
        }
        
        // Update partition progress state
        partition_state.bytes_written += data.len() as u64;
        
        // Check if partition is complete
        let expected_size = partition_state.range.end - partition_state.range.start + 1;
        if partition_state.bytes_written >= expected_size {
            partition_state.completed = true;
        }
        
        Ok(())
    }    
    /// Atomically finalize the download
    /// 
    /// Syncs all pending writes, performs atomic rename from .download to final name,
    /// and cleans up all temporary files.
    /// Atomically finalize the download
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Any partition is not complete
    /// - File sync operations fail
    /// - Atomic rename fails
    /// - File system operations fail
    pub async fn finalize(&self) -> Result<(), HttpError> {
        // Verify all partitions are complete
        for partition in &self.partition_states {
            if !partition.completed {
                return Err(crate::error::request(format!(
                    "Partition {} not complete before finalization", 
                    partition.partition_id
                )));
            }
        }
        
        // Sync all pending writes to disk
        {
            let file = self.file_handle.lock().await;
            
            file.sync_all().await
                .map_err(|e| crate::error::request(format!("Failed to sync file: {e}")))?;
        }
        
        // Atomic rename from .download to final name
        tokio::fs::rename(&self.temp_path, &self.target_path).await
            .map_err(|e| crate::error::request(format!("Failed to rename temp file: {e}")))?;

        // File handle is automatically dropped here after successful rename
        
        // Clean up .part files for each partition
        for partition in &self.partition_states {
            let part_file = self.target_path.with_extension(format!("part{}", partition.partition_id));
            if part_file.exists()
                && let Err(e) = tokio::fs::remove_file(&part_file).await {
                    eprintln!("Warning: Failed to clean up part file {}: {e}", part_file.display());
                }
        }
        
        // Remove .download.json metadata if it exists
        let metadata_file = self.temp_path.with_extension("download.json");
        if metadata_file.exists()
            && let Err(e) = tokio::fs::remove_file(&metadata_file).await {
                eprintln!("Warning: Failed to clean up metadata file {}: {e}", metadata_file.display());
            }
        
        Ok(())
    }
    
    /// Get completion status of all partitions
    #[must_use] 
    pub fn is_complete(&self) -> bool {
        !self.partition_states.is_empty() && 
        self.partition_states.iter().all(|entry| entry.completed)
    }
    
    /// Get completion percentage (0.0 to 1.0)
    #[must_use] 
    pub fn completion_percentage(&self) -> f64 {
        if self.partition_states.is_empty() {
            return 0.0;
        }
        
        let total_written: u64 = self.partition_states.iter()
            .map(|entry| entry.bytes_written)
            .sum();
            
        if let Some(total_size) = self.total_size {
            // Precision loss is acceptable for percentage calculations
            #[allow(clippy::cast_precision_loss)]
            let result = total_written as f64 / total_size as f64;
            result
        } else {
            // Calculate from partition ranges
            let total_expected: u64 = self.partition_states.iter()
                .map(|entry| entry.range.end - entry.range.start + 1)
                .sum();
            // Precision loss is acceptable for percentage calculations
            #[allow(clippy::cast_precision_loss)]
            let result = total_written as f64 / total_expected as f64;
            result
        }
    }
}