// packages/client/src/operations/download_config.rs
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

/// Configuration for partitioned downloads with intelligent defaults
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadConfig {
    /// URL to download from
    pub url: String,

    /// Number of concurrent partitions
    /// None = auto-detect based on file size:
    /// - < 10MB: 1 partition (no partitioning)
    /// - 10MB-100MB: 4 partitions
    /// - 100MB-1GB: 8 partitions
    /// - > 1GB: 16 partitions
    pub partition_count: Option<usize>,

    /// Enable resume from existing .part files
    pub resume: bool,

    /// Chunk size for each read operation (default 8KB)
    pub chunk_size: Option<usize>,

    /// Target download directory
    pub download_directory: Option<PathBuf>,

    /// Custom filename override
    pub custom_filename: Option<String>,

    /// Progress reporting interval (default 500ms)
    pub progress_interval: Duration,

    /// Enable progress reporting (default true)
    pub enable_progress: bool,

    /// Enable bandwidth calculation for progress reports (default true)
    pub bandwidth_calculation: bool,

    /// Timeout for chunk processing operations (default 30 seconds)
    pub chunk_processing_timeout: Duration,

    /// Timeout for HEAD requests during capability detection (default 10 seconds)
    pub head_request_timeout: Duration,

    /// Timeout for Range request tests (default 5 seconds)
    pub range_request_timeout: Duration,

    /// Edge case handling configuration
    pub edge_case_config: EdgeCaseConfig,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            partition_count: None, // Smart auto-detection
            resume: true,
            chunk_size: Some(8192), // 8KB chunks
            download_directory: None,
            custom_filename: None,
            progress_interval: Duration::from_millis(500), // 500ms progress updates
            enable_progress: true,
            bandwidth_calculation: true,
            chunk_processing_timeout: Duration::from_secs(30), // 30 second timeout
            head_request_timeout: Duration::from_secs(10), // 10 second timeout
            range_request_timeout: Duration::from_secs(5), // 5 second timeout
            edge_case_config: EdgeCaseConfig::default(),
        }
    }
}

impl DownloadConfig {
    /// Create new config with URL
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Default::default()
        }
    }

    /// Set specific partition count (overrides auto-detection)
    #[must_use]
    pub fn partition_count(mut self, count: usize) -> Self {
        self.partition_count = Some(count);
        self
    }

    /// Disable resume capability
    #[must_use]
    pub fn no_resume(mut self) -> Self {
        self.resume = false;
        self
    }

    /// Set chunk size for read operations
    #[must_use]
    pub fn chunk_size(mut self, size: usize) -> Self {
        self.chunk_size = Some(size);
        self
    }

    /// Set download directory
    #[must_use]
    pub fn download_directory(mut self, dir: PathBuf) -> Self {
        self.download_directory = Some(dir);
        self
    }

    /// Set custom filename
    #[must_use]
    pub fn filename(mut self, filename: String) -> Self {
        self.custom_filename = Some(filename);
        self
    }

    /// Set progress reporting interval
    #[must_use]
    pub fn progress_interval(mut self, interval: Duration) -> Self {
        self.progress_interval = interval;
        self
    }

    /// Disable progress reporting
    #[must_use]
    pub fn no_progress(mut self) -> Self {
        self.enable_progress = false;
        self
    }

    /// Disable bandwidth calculation in progress reports
    #[must_use]
    pub fn no_bandwidth_calculation(mut self) -> Self {
        self.bandwidth_calculation = false;
        self
    }

    /// Calculate smart partition count based on file size and connection quality
    ///
    /// Research-based thresholds optimized for HTTP/3 performance:
    /// - < 10MB: 1 partition (overhead not worth parallelization)
    /// - 10MB - 100MB: 4 partitions (sweet spot for most connections)
    /// - 100MB - 1GB: 8 partitions (maximize throughput without overwhelming)
    /// - > 1GB: 16 partitions (large files benefit from aggressive parallelization)
    #[must_use]
    pub fn smart_partition_count(file_size: Option<u64>) -> usize {
        match file_size {
            Some(size) if size < 10_485_760 => 1, // < 10MB: no partitioning
            Some(size) if size < 104_857_600 => 4, // 10MB-100MB: 4 partitions
            Some(size) if size < 1_073_741_824 => 8, // 100MB-1GB: 8 partitions
            Some(_) => 16,                        // > 1GB: 16 partitions
            None => 4,                            // Unknown size: conservative default
        }
    }

    /// Resolve partition count considering user preference and file size
    #[must_use]
    pub fn resolve_partition_count(&self, content_length: Option<u64>) -> usize {
        match self.partition_count {
            Some(count) => count,                                // User-specified
            None => Self::smart_partition_count(content_length), // Auto-detect
        }
    }
}

/// Edge case handling configuration for robust downloads
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EdgeCaseConfig {
    /// Server interaction settings
    pub server_settings: ServerSettings,
    /// Partition management settings
    pub partition_settings: PartitionSettings,
    /// Cleanup configuration
    pub cleanup_config: CleanupConfig,
    /// Retry configuration
    pub retry_config: RetryConfig,
    /// Validation settings
    pub validation_settings: ValidationSettings,
}

/// Server interaction configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSettings {
    /// Enable server capability detection
    pub detect_capabilities: bool,
}

/// Partition management configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionSettings {
    /// Enable partition validation
    pub validate_partitions: bool,
    /// Allow partition count changes during resume
    pub allow_count_changes: bool,
}

/// Retry configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    /// Maximum retry attempts for failed operations
    pub max_attempts: usize,
    /// Initial retry delay
    pub initial_delay: Duration,
    /// Maximum retry delay
    pub max_delay: Duration,
}

/// Validation settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationSettings {
    /// Enable integrity checking
    pub enable_integrity_checking: bool,
    /// Enable resume validation
    pub enable_resume_validation: bool,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            detect_capabilities: true,
        }
    }
}

impl Default for PartitionSettings {
    fn default() -> Self {
        Self {
            validate_partitions: true,
            allow_count_changes: true,
        }
    }
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(30),
        }
    }
}

impl Default for ValidationSettings {
    fn default() -> Self {
        Self {
            enable_integrity_checking: true,
            enable_resume_validation: true,
        }
    }
}

/// Configuration for download cleanup operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupConfig {
    /// Age threshold for considering downloads stale
    pub stale_threshold: Duration,
    /// Cleanup behavior settings
    pub behavior: CleanupBehavior,
    /// Maximum number of cleanup operations per session
    pub max_cleanup_operations: usize,
}

/// Cleanup behavior configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupBehavior {
    /// Whether to check `ETag` changes for staleness
    pub check_etag_changes: bool,
    /// Whether to remove orphaned .part files
    pub remove_orphaned_parts: bool,
    /// Whether to perform cleanup on startup
    pub cleanup_on_startup: bool,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        Self {
            stale_threshold: Duration::from_secs(7 * 24 * 3600), // 7 days
            behavior: CleanupBehavior::default(),
            max_cleanup_operations: 100,
        }
    }
}

impl Default for CleanupBehavior {
    fn default() -> Self {
        Self {
            check_etag_changes: true,
            remove_orphaned_parts: true,
            cleanup_on_startup: false, // Conservative default
        }
    }
}
