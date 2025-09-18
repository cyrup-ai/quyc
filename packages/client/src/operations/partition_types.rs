// packages/client/src/operations/partition_types.rs
use bytes::Bytes;
use std::time::Instant;
use serde::{Deserialize, Serialize};

/// Internal chunk type for coordinating between partition downloaders
/// NOTE: This is separate from `HttpDownloadChunk` which is the external API
#[derive(Debug, Clone)]
pub enum PartitionChunk {
    /// Data received for a specific partition
    Data { 
        partition_id: usize,
        data: Bytes,
        offset: u64,
        is_final_for_partition: bool,
        timestamp: Instant,
    },
    
    /// Progress update for a specific partition
    Progress {
        partition_id: usize,
        downloaded: u64,
        total_for_partition: u64,
    },
    
    /// Partition completed successfully
    Complete { 
        partition_id: usize,
        total_bytes: u64,
    },
    
    /// Error in specific partition
    Error { 
        partition_id: usize,
        message: String,
        recoverable: bool,
    },
}/// State tracking for individual partitions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionState {
    pub id: usize,
    pub range: ByteRange,
    pub downloaded: u64,
    pub total: u64,
    pub status: PartitionStatus,
}

/// Status of individual partition
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartitionStatus {
    Pending,
    InProgress,
    Complete,
    Failed,
}/// Byte range for HTTP Range header generation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteRange {
    pub start: u64,
    pub end: Option<u64>, // None means "to end of file"
}

impl ByteRange {
    /// Create a new byte range
    #[must_use] 
    pub fn new(start: u64, end: Option<u64>) -> Self {
        Self { start, end }
    }
    
    /// Convert to HTTP Range header value
    /// Examples: "bytes=0-1023", "bytes=1024-2047", "bytes=2048-"
    #[must_use] 
    pub fn to_header_value(&self) -> String {
        match self.end {
            Some(end) => format!("bytes={}-{}", self.start, end),
            None => format!("bytes={}-", self.start),
        }
    }
    
    /// Calculate partition boundaries for a file
    #[must_use] 
    pub fn calculate_partitions(file_size: u64, partition_count: usize) -> Vec<ByteRange> {
        if partition_count <= 1 {
            return vec![ByteRange::new(0, None)];
        }
        
        let chunk_size = file_size / partition_count as u64;
        let mut ranges = Vec::with_capacity(partition_count);
        
        for i in 0..partition_count {
            let start = i as u64 * chunk_size;
            let end = if i == partition_count - 1 {
                None // Last partition goes to end of file
            } else {
                Some(start + chunk_size - 1)
            };
            ranges.push(ByteRange::new(start, end));
        }
        
        ranges
    }    /// Get the size of this range (if known)
    #[must_use] 
    pub fn size(&self) -> Option<u64> {
        self.end.map(|end| end - self.start + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_byte_range_header_generation() {
        assert_eq!(
            ByteRange::new(0, Some(1023)).to_header_value(),
            "bytes=0-1023"
        );
        assert_eq!(
            ByteRange::new(1024, Some(2047)).to_header_value(),
            "bytes=1024-2047"
        );
        assert_eq!(
            ByteRange::new(2048, None).to_header_value(),
            "bytes=2048-"
        );
    }
    
    #[test]
    fn test_partition_calculation() {
        let ranges = ByteRange::calculate_partitions(1000, 4);
        assert_eq!(ranges.len(), 4);
        assert_eq!(ranges[0], ByteRange::new(0, Some(249)));
        assert_eq!(ranges[1], ByteRange::new(250, Some(499)));
        assert_eq!(ranges[2], ByteRange::new(500, Some(749)));
        assert_eq!(ranges[3], ByteRange::new(750, None));
    }
}