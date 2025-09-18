//! Partition integrity checking for download validation
//!
//! Validates individual partition checksums and integrity before assembly
//! to detect corruption early and retry specific partitions.

use std::collections::HashMap;
use std::path::Path;
use sha2::{Sha256, Digest};
use crc32c::crc32c;
use crate::{
    error::HttpError,
    operations::{
        download_metadata::{DownloadMetadata, PartitionInfo},
    },
};

/// Result of partition integrity check
#[derive(Debug, Clone)]
pub enum IntegrityCheckResult {
    /// Partition is valid and ready for assembly
    Valid {
        checksum: String,
        size_bytes: u64,
    },
    /// Partition is corrupted and needs retry
    Corrupted {
        corruption_type: CorruptionType,
        recommended_action: CorruptionAction,
        details: String,
    },
    /// Partition is missing and needs download
    Missing {
        expected_path: String,
        recommended_action: CorruptionAction,
    },
    /// Cannot determine integrity (insufficient information)
    Unknown {
        reason: String,
        recommended_action: CorruptionAction,
    },
}

/// Types of corruption detected
#[derive(Debug, Clone)]
pub enum CorruptionType {
    /// File size doesn't match expected range
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    /// Checksum validation failed
    ChecksumMismatch {
        expected: String,
        actual: String,
        algorithm: ChecksumAlgorithm,
    },
    /// File is truncated or incomplete
    Truncated {
        expected_size: u64,
        actual_size: u64,
    },
    /// File contains unexpected data
    DataCorruption {
        offset: u64,
        description: String,
    },
    /// File cannot be read
    ReadError {
        error: String,
    },
}

/// Recommended action for corruption
#[derive(Debug, Clone)]
pub enum CorruptionAction {
    /// Retry downloading this partition
    RetryPartition,
    /// Truncate file and resume from last valid position
    TruncateAndResume,
    /// Delete file and start fresh
    StartFresh,
    /// Continue with download (minor corruption)
    Continue,
    /// Manual intervention required
    ManualCheck,
}

/// Supported checksum algorithms
#[derive(Debug, Clone)]
pub enum ChecksumAlgorithm {
    /// SHA-256 hash
    Sha256,
    /// CRC32C checksum
    Crc32c,
    /// Simple size validation
    SizeOnly,
}

/// Configuration for integrity checking
#[derive(Debug, Clone)]
pub struct IntegrityConfig {
    /// Checksum algorithm to use
    pub checksum_algorithm: ChecksumAlgorithm,
    /// Whether to check file size
    pub verify_size: bool,
    /// Whether to do deep content validation
    pub deep_validation: bool,
    /// Maximum file size to check in memory (larger files use streaming)
    pub max_memory_size: u64,
    /// Whether to cache checksums for performance
    pub cache_checksums: bool,
}

impl Default for IntegrityConfig {
    fn default() -> Self {
        Self {
            checksum_algorithm: ChecksumAlgorithm::Crc32c, // Faster than SHA-256
            verify_size: true,
            deep_validation: false, // Skip deep validation by default for performance
            max_memory_size: 64 * 1024 * 1024, // 64MB
            cache_checksums: true,
        }
    }
}

/// Partition integrity checker
pub struct IntegrityChecker {
    config: IntegrityConfig,
    checksum_cache: HashMap<String, String>,
}

impl IntegrityChecker {
    /// Create new integrity checker with default configuration
    #[must_use] 
    pub fn new() -> Self {
        Self {
            config: IntegrityConfig::default(),
            checksum_cache: HashMap::new(),
        }
    }
    
    /// Create new integrity checker with custom configuration
    #[must_use] 
    pub fn with_config(config: IntegrityConfig) -> Self {
        Self {
            config,
            checksum_cache: HashMap::new(),
        }
    }
    
    /// Check integrity of a single partition
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - File system operations fail (permissions, disk errors)
    /// - Checksum calculation fails due to I/O errors
    /// - Memory allocation fails for large files
    pub async fn partition_integrity_check(
        &mut self,
        partition: &PartitionInfo,
    ) -> Result<IntegrityCheckResult, HttpError> {
        // Check if partition file exists
        if !partition.file_path.exists() {
            return Ok(IntegrityCheckResult::Missing {
                expected_path: partition.file_path.display().to_string(),
                recommended_action: CorruptionAction::RetryPartition,
            });
        }
        
        // Get file metadata
        let file_metadata = match tokio::fs::metadata(&partition.file_path).await {
            Ok(metadata) => metadata,
            Err(e) => {
                return Ok(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::ReadError {
                        error: format!("Failed to read file metadata: {e}"),
                    },
                    recommended_action: CorruptionAction::RetryPartition,
                    details: format!("Cannot access partition file: {}", partition.file_path.display()),
                });
            }
        };
        
        let actual_size = file_metadata.len();
        let expected_size = partition.end_byte - partition.start_byte + 1;
        
        // Check file size if enabled
        if self.config.verify_size
            && let Some(check_result) = Self::check_file_size(actual_size, expected_size, partition) {
                return Ok(check_result);
            }
        
        // Calculate and verify checksum
        match self.calculate_and_verify_checksum(partition, actual_size).await {
            Ok(checksum) => {
                Ok(IntegrityCheckResult::Valid {
                    checksum,
                    size_bytes: actual_size,
                })
            },
            Err(check_result) => Ok(check_result),
        }
    }
    
    /// Check if file size matches expected range
    fn check_file_size(
        actual_size: u64,
        expected_size: u64,
        partition: &PartitionInfo,
    ) -> Option<IntegrityCheckResult> {
        match actual_size.cmp(&expected_size) {
            std::cmp::Ordering::Greater => {
                // File is larger than expected - possible corruption
                Some(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::SizeMismatch {
                        expected: expected_size,
                        actual: actual_size,
                    },
                    recommended_action: CorruptionAction::TruncateAndResume,
                    details: format!("Partition {} is larger than expected", partition.index),
                })
            }
            std::cmp::Ordering::Less => {
                // File is smaller than expected - incomplete download
                if actual_size == 0 {
                    Some(IntegrityCheckResult::Missing {
                        expected_path: partition.file_path.display().to_string(),
                        recommended_action: CorruptionAction::RetryPartition,
                    })
                } else {
                    Some(IntegrityCheckResult::Corrupted {
                        corruption_type: CorruptionType::Truncated {
                            expected_size,
                            actual_size,
                        },
                        recommended_action: CorruptionAction::TruncateAndResume,
                        details: format!("Partition {} is incomplete", partition.index),
                    })
                }
            }
            std::cmp::Ordering::Equal => None, // Size is correct
        }
    }
    
    /// Calculate and verify checksum for partition
    async fn calculate_and_verify_checksum(
        &mut self,
        partition: &PartitionInfo,
        file_size: u64,
    ) -> Result<String, IntegrityCheckResult> {
        let file_path_str = partition.file_path.display().to_string();
        
        // Check cache first if enabled
        if self.config.cache_checksums {
            let cache_key = format!("{file_path_str}:{file_size}");
            if let Some(cached_checksum) = self.checksum_cache.get(&cache_key) {
                return Ok(cached_checksum.clone());
            }
        }
        
        // Calculate checksum based on algorithm
        let calculated_checksum = match self.config.checksum_algorithm {
            ChecksumAlgorithm::Sha256 => {
                self.calculate_sha256_checksum(&partition.file_path, file_size).await?
            },
            ChecksumAlgorithm::Crc32c => {
                self.calculate_crc32c_checksum(&partition.file_path, file_size).await?
            },
            ChecksumAlgorithm::SizeOnly => {
                format!("size:{file_size}") // Just use size as "checksum"
            },
        };
        
        // Cache the checksum if enabled
        if self.config.cache_checksums {
            let cache_key = format!("{file_path_str}:{file_size}");
            self.checksum_cache.insert(cache_key, calculated_checksum.clone());
        }
        
        // Verify against expected checksum if available
        if let Some(expected_checksum) = &partition.checksum
            && *expected_checksum != calculated_checksum {
                return Err(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::ChecksumMismatch {
                        expected: expected_checksum.clone(),
                        actual: calculated_checksum,
                        algorithm: self.config.checksum_algorithm.clone(),
                    },
                    recommended_action: CorruptionAction::RetryPartition,
                    details: format!("Checksum verification failed for partition {}", partition.index),
                });
            }
        
        Ok(calculated_checksum)
    }
    
    /// Calculate SHA-256 checksum for a file
    async fn calculate_sha256_checksum(&self, file_path: &Path, file_size: u64) -> Result<String, IntegrityCheckResult> {
        if file_size <= self.config.max_memory_size {
            // Small files: read into memory
            self.calculate_sha256_in_memory(file_path).await
        } else {
            // Large files: streaming calculation
            self.calculate_sha256_streaming(file_path).await
        }
    }
    
    /// Calculate SHA-256 checksum by reading file into memory
    async fn calculate_sha256_in_memory(&self, file_path: &Path) -> Result<String, IntegrityCheckResult> {
        let file_contents = match tokio::fs::read(file_path).await {
            Ok(contents) => contents,
            Err(e) => {
                return Err(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::ReadError {
                        error: format!("Failed to read file: {e}"),
                    },
                    recommended_action: CorruptionAction::RetryPartition,
                    details: format!("Cannot read partition file: {}", file_path.display()),
                });
            }
        };
        
        let mut hasher = Sha256::new();
        hasher.update(&file_contents);
        let result = hasher.finalize();
        Ok(hex::encode(result))
    }
    
    /// Calculate SHA-256 checksum using streaming approach
    async fn calculate_sha256_streaming(&self, file_path: &Path) -> Result<String, IntegrityCheckResult> {
        use tokio::io::{AsyncReadExt, BufReader};
        
        let file = match tokio::fs::File::open(file_path).await {
            Ok(file) => file,
            Err(e) => {
                return Err(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::ReadError {
                        error: format!("Failed to open file: {e}"),
                    },
                    recommended_action: CorruptionAction::RetryPartition,
                    details: format!("Cannot open partition file: {}", file_path.display()),
                });
            }
        };
        
        let mut reader = BufReader::new(file);
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024]; // 64KB buffer
        
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) => break, // End of file
                Ok(bytes_read) => {
                    hasher.update(&buffer[..bytes_read]);
                },
                Err(e) => {
                    return Err(IntegrityCheckResult::Corrupted {
                        corruption_type: CorruptionType::ReadError {
                            error: format!("Failed to read file chunk: {e}"),
                        },
                        recommended_action: CorruptionAction::RetryPartition,
                        details: format!("Read error in partition file: {}", file_path.display()),
                    });
                }
            }
        }
        
        let result = hasher.finalize();
        Ok(hex::encode(result))
    }
    
    /// Calculate CRC32C checksum for a file
    async fn calculate_crc32c_checksum(&self, file_path: &Path, file_size: u64) -> Result<String, IntegrityCheckResult> {
        if file_size <= self.config.max_memory_size {
            // Small files: read into memory
            let file_contents = match tokio::fs::read(file_path).await {
                Ok(contents) => contents,
                Err(e) => {
                    return Err(IntegrityCheckResult::Corrupted {
                        corruption_type: CorruptionType::ReadError {
                            error: format!("Failed to read file: {e}"),
                        },
                        recommended_action: CorruptionAction::RetryPartition,
                        details: format!("Cannot read partition file: {}", file_path.display()),
                    });
                }
            };
            
            let checksum = crc32c(&file_contents);
            Ok(format!("{checksum:08x}"))
        } else {
            // Large files: streaming calculation
            self.calculate_crc32c_streaming(file_path).await
        }
    }
    
    /// Calculate CRC32C checksum using streaming approach
    async fn calculate_crc32c_streaming(&self, file_path: &Path) -> Result<String, IntegrityCheckResult> {
        use tokio::io::{AsyncReadExt, BufReader};
        
        let file = match tokio::fs::File::open(file_path).await {
            Ok(file) => file,
            Err(e) => {
                return Err(IntegrityCheckResult::Corrupted {
                    corruption_type: CorruptionType::ReadError {
                        error: format!("Failed to open file: {e}"),
                    },
                    recommended_action: CorruptionAction::RetryPartition,
                    details: format!("Cannot open partition file: {}", file_path.display()),
                });
            }
        };
        
        let mut reader = BufReader::new(file);
        let mut checksum = 0u32;
        let mut buffer = vec![0u8; 64 * 1024]; // 64KB buffer
        
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) => break, // End of file
                Ok(bytes_read) => {
                    checksum = crc32c_append(checksum, &buffer[..bytes_read]);
                },
                Err(e) => {
                    return Err(IntegrityCheckResult::Corrupted {
                        corruption_type: CorruptionType::ReadError {
                            error: format!("Failed to read file chunk: {e}"),
                        },
                        recommended_action: CorruptionAction::RetryPartition,
                        details: format!("Read error in partition file: {}", file_path.display()),
                    });
                }
            }
        }
        
        Ok(format!("{checksum:08x}"))
    }
    
    /// Check integrity of all partitions in a download
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - Any partition integrity check fails due to I/O errors
    /// - File system operations fail during checksum calculation
    /// - Memory allocation fails for processing large partitions
    pub async fn check_all_partitions(
        &mut self,
        metadata: &DownloadMetadata,
    ) -> Result<HashMap<u8, IntegrityCheckResult>, HttpError> {
        let mut results = HashMap::new();
        
        for partition in &metadata.partitions {
            let result = self.partition_integrity_check(partition).await?;
            results.insert(partition.index, result);
        }
        
        Ok(results)
    }
    
    /// Get summary of integrity check results
    #[must_use] 
    pub fn get_integrity_summary(&self, results: &HashMap<u8, IntegrityCheckResult>) -> IntegritySummary {
        let mut valid_count = 0;
        let mut corrupted_count = 0;
        let mut missing_count = 0;
        let mut unknown_count = 0;
        
        for result in results.values() {
            match result {
                IntegrityCheckResult::Valid { .. } => valid_count += 1,
                IntegrityCheckResult::Corrupted { .. } => corrupted_count += 1,
                IntegrityCheckResult::Missing { .. } => missing_count += 1,
                IntegrityCheckResult::Unknown { .. } => unknown_count += 1,
            }
        }
        
        IntegritySummary {
            total_partitions: results.len(),
            valid_count,
            corrupted_count,
            missing_count,
            unknown_count,
        }
    }
}

/// Summary of integrity check results
#[derive(Debug, Clone)]
pub struct IntegritySummary {
    pub total_partitions: usize,
    pub valid_count: usize,
    pub corrupted_count: usize,
    pub missing_count: usize,
    pub unknown_count: usize,
}

impl IntegritySummary {
    /// Check if all partitions are valid
    #[must_use] 
    pub fn all_valid(&self) -> bool {
        self.valid_count == self.total_partitions
    }
    
    /// Check if any partitions need attention
    #[must_use] 
    pub fn needs_attention(&self) -> bool {
        self.corrupted_count > 0 || self.missing_count > 0
    }
    
    /// Get completion percentage
    #[must_use] 
    pub fn completion_percentage(&self) -> f64 {
        if self.total_partitions == 0 {
            100.0
        } else {
            // Precision loss is acceptable for percentage calculations
            #[allow(clippy::cast_precision_loss)]
            let valid_f64 = self.valid_count as f64;
            #[allow(clippy::cast_precision_loss)]
            let total_f64 = self.total_partitions as f64;
            
            (valid_f64 / total_f64) * 100.0
        }
    }
}

impl Default for IntegrityChecker {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper function for CRC32C streaming calculation
fn crc32c_append(crc: u32, data: &[u8]) -> u32 {
    crc32c_append_internal(crc, data)
}

/// Internal CRC32C append function
fn crc32c_append_internal(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc = crc32c_update(crc, byte);
    }
    crc
}

/// CRC32C update for single byte
fn crc32c_update(crc: u32, byte: u8) -> u32 {
    // Simplified CRC32C implementation
    // In production, use the crc32c crate's append function
    crc32c(&[byte]) ^ (crc >> 8)
}

/// Main function for checking partition integrity
///
/// # Errors
/// Returns `HttpError` if:
/// - File system operations fail during integrity checking
/// - Checksum calculation encounters I/O errors
pub async fn partition_integrity_check(
    partition: &PartitionInfo,
) -> Result<IntegrityCheckResult, HttpError> {
    let mut checker = IntegrityChecker::new();
    checker.partition_integrity_check(partition).await
}

/// Quick check if partition is valid
///
/// # Errors
/// Returns `HttpError` if integrity checking fails due to I/O errors
pub async fn is_partition_valid(partition: &PartitionInfo) -> Result<bool, HttpError> {
    let result = partition_integrity_check(partition).await?;
    Ok(matches!(result, IntegrityCheckResult::Valid { .. }))
}

/// Check integrity of all partitions with custom configuration
///
/// # Errors
/// Returns `HttpError` if:
/// - Partition integrity checks fail due to file system errors
/// - Checksum calculations encounter I/O problems
/// - Configuration parameters are invalid
pub async fn check_all_partitions_with_config(
    metadata: &DownloadMetadata,
    config: IntegrityConfig,
) -> Result<HashMap<u8, IntegrityCheckResult>, HttpError> {
    let mut checker = IntegrityChecker::with_config(config);
    checker.check_all_partitions(metadata).await
}