use crate::operations::download_config::DownloadConfig;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PartitionManager {
    #[allow(dead_code)]
    config: DownloadConfig,
    base_path: PathBuf,
    metadata_path: PathBuf,
    part_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
    pub size: u64,
}

impl PartitionManager {
    /// Create new partition manager for a download
    pub fn new(config: DownloadConfig, target_path: impl AsRef<Path>) -> Self {
        let base_path = target_path.as_ref().to_path_buf();
        let partition_count = u8::try_from(config.partition_count.unwrap_or(1)).unwrap_or(1); // Fallback to 1 if conversion fails

        println!(
            "🔧 DEBUG: PartitionManager::new() - base_path: {}, partition_count: {partition_count}",
            base_path.display()
        );

        let metadata_path = Self::generate_metadata_path(&base_path);
        let part_paths = Self::generate_part_paths(&base_path, partition_count);

        println!(
            "🔧 DEBUG: PartitionManager created - metadata_path: {}, part_paths: {part_paths:?}",
            metadata_path.display()
        );

        Self {
            config,
            base_path,
            metadata_path,
            part_paths,
        }
    }

    /// Get the base path for this partition manager
    #[must_use]
    pub fn base_path(&self) -> &std::path::Path {
        &self.base_path
    }

    /// Calculate partition boundaries based on file size
    /// Based on manic's algorithm: `file_size` / `partition_count`
    #[must_use]
    pub fn calculate_partitions(file_size: u64, num_partitions: u8) -> Vec<ByteRange> {
        if num_partitions <= 1 || file_size == 0 {
            return vec![ByteRange {
                start: 0,
                end: file_size.saturating_sub(1),
                size: file_size,
            }];
        }

        let chunk_size = file_size / u64::from(num_partitions);
        let mut partitions = Vec::new();

        for i in 0..num_partitions {
            let start = u64::from(i) * chunk_size;
            let end = if i == num_partitions - 1 {
                file_size - 1 // Last partition gets remainder
            } else {
                start + chunk_size - 1
            };

            partitions.push(ByteRange {
                start,
                end,
                size: end - start + 1,
            });
        }

        partitions
    }

    /// Generate .part file paths in same directory as target
    /// Pattern: target.part1, target.part2, etc.
    fn generate_part_paths(base_path: &Path, partition_count: u8) -> Vec<PathBuf> {
        (1..=partition_count)
            .map(|i| {
                let mut part_path = base_path.as_os_str().to_owned();
                part_path.push(format!(".part{i}"));
                PathBuf::from(part_path)
            })
            .collect()
    }

    /// Generate metadata file path (.download.json)
    fn generate_metadata_path(base_path: &Path) -> PathBuf {
        let mut meta_path = base_path.as_os_str().to_owned();
        meta_path.push(".download.json");
        PathBuf::from(meta_path)
    }

    /// Get all partition file paths
    #[must_use]
    pub fn part_file_paths(&self) -> &[PathBuf] {
        &self.part_paths
    }

    /// Get metadata file path
    #[must_use]
    pub fn metadata_path(&self) -> &Path {
        &self.metadata_path
    }
}
