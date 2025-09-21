//! Part File Assembler - Fallback assembly from completed .part files

use std::path::{Path, PathBuf};
use tokio::fs::File;


use crate::{
    error::HttpError,
    operations::download_metadata::{DownloadMetadata, PartitionInfo},
};

/// Alternative assembler for sequential assembly from .part files
/// 
/// Provides fallback assembly when streaming assembly is not used or
/// for recovery from existing .part files. Uses `tokio::io::copy` for
/// efficient streaming without loading entire files into memory.
pub struct PartAssembler {
    target_path: PathBuf,
    temp_path: PathBuf,
}

impl PartAssembler {
    /// Create new part assembler
    pub fn new(target_path: impl AsRef<Path>) -> Self {
        let target_path = target_path.as_ref().to_path_buf();
        let temp_path = target_path.with_extension("assembling");
        
        Self {
            target_path,
            temp_path,
        }
    }
    
    /// Assemble final file from .part files using streaming
    /// 
    /// Streams each .part file sequentially to output without loading
    /// entire files into memory. Performs atomic rename after assembly.
    /// Assemble downloaded parts into final file
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - File I/O operations fail (create, open, copy, rename)
    /// - Part files are missing or incomplete
    /// - File size validation fails
    /// - Cleanup operations fail
    pub async fn assemble_from_parts(&self, metadata: &DownloadMetadata) -> Result<(), HttpError> {
        // Create temp output file
        let mut output_file = File::create(&self.temp_path).await
            .map_err(|e| crate::error::request(format!("Failed to create assembly file: {e}")))?;
        
        // Sort partitions by start byte to ensure correct order
        let mut sorted_partitions = metadata.partitions.clone();
        sorted_partitions.sort_by_key(|p| p.start_byte);
        
        // Stream each .part file to output
        for partition in &sorted_partitions {
            if !partition.completed {
                return Err(crate::error::request(format!(
                    "Partition {} not completed", 
                    partition.index
                )));
            }
            
            if !partition.file_path.exists() {
                return Err(crate::error::request(format!(
                    "Part file not found: {}", 
                    partition.file_path.display()
                )));
            }
            
            // Stream part file to output using tokio::io::copy for efficiency
            let mut part_file = File::open(&partition.file_path).await
                .map_err(|e| crate::error::request(format!("Failed to open part file {}: {}", partition.file_path.display(), e)))?;
            
            let bytes_copied = tokio::io::copy(&mut part_file, &mut output_file).await
                .map_err(|e| crate::error::request(format!("Failed to copy part file data: {e}")))?;
            
            // Verify copied size matches expected
            let expected_size = partition.end_byte - partition.start_byte + 1;
            if bytes_copied != expected_size {
                return Err(crate::error::request(format!(
                    "Part file size mismatch: copied {bytes_copied} bytes, expected {expected_size} bytes"
                )));
            }
        }
        
        // Sync all writes to disk
        output_file.sync_all().await
            .map_err(|e| crate::error::request(format!("Failed to sync assembly file: {e}")))?;
        
        // Drop file handle before rename
        drop(output_file);
        
        // Atomic rename to final location
        tokio::fs::rename(&self.temp_path, &self.target_path).await
            .map_err(|e| crate::error::request(format!("Failed to rename assembled file: {e}")))?;
        
        // Clean up .part files after successful assembly
        self.cleanup_part_files(&sorted_partitions).await?;
        
        Ok(())
    }
    
    /// Clean up .part files and metadata after successful assembly
    async fn cleanup_part_files(&self, partitions: &[PartitionInfo]) -> Result<(), HttpError> {
        for partition in partitions {
            if partition.file_path.exists()
                && let Err(e) = tokio::fs::remove_file(&partition.file_path).await {
                    eprintln!("Warning: Failed to clean up part file {}: {}", partition.file_path.display(), e);
                }
        }
        
        // Remove metadata file if it exists
        let metadata_file = self.target_path.with_extension("download.json");
        if metadata_file.exists()
            && let Err(e) = tokio::fs::remove_file(&metadata_file).await {
                eprintln!("Warning: Failed to clean up metadata file {}: {e}", metadata_file.display());
            }
        
        Ok(())
    }
    
    /// Verify all .part files exist and are complete before assembly
    /// Verify all .part files exist and are complete before assembly
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Any partition is not marked as completed
    /// - Part files are missing from filesystem
    /// - File size validation fails
    /// - File metadata cannot be read
    pub fn validate_parts(&self, metadata: &DownloadMetadata) -> Result<(), HttpError> {
        for partition in &metadata.partitions {
            if !partition.completed {
                return Err(crate::error::request(format!(
                    "Partition {} not marked as completed", 
                    partition.index
                )));
            }
            
            if !partition.file_path.exists() {
                return Err(crate::error::request(format!(
                    "Part file missing: {}", 
                    partition.file_path.display()
                )));
            }
            
            // Verify part file size
            let file_size = partition.file_path.metadata()
                .map_err(|e| crate::error::request(format!("Failed to read part file metadata: {e}")))?
                .len();
            
            let expected_size = partition.end_byte - partition.start_byte + 1;
            if file_size != expected_size {
                return Err(crate::error::request(format!(
                    "Part file size mismatch: {file_size} bytes, expected {expected_size} bytes"
                )));
            }
        }
        
        Ok(())
    }
}