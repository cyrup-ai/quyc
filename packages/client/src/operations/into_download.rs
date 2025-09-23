// packages/client/src/operations/into_download.rs
use super::download_config::DownloadConfig;
use crate::error::HttpError;

/// Trait for types that can be converted into download configurations
///
/// This enables method overloading for the `download_file()` API:
/// - `download_file("url")` - Simple string download
/// - `download_file(config)` - Advanced partitioned download
#[allow(private_bounds)]
pub trait IntoDownload: IntoDownloadSealed {
    /// Convert into download configuration
    /// Convert into a download configuration
    ///
    /// # Errors
    /// Returns `HttpError` if:
    /// - URL parsing fails for string inputs
    /// - Configuration validation fails
    fn into_download_config(self) -> Result<DownloadConfig, HttpError>;
}

/// Sealed trait to prevent external implementations
pub(crate) trait IntoDownloadSealed {}

// Implementations for supported types
impl IntoDownloadSealed for String {}
impl IntoDownloadSealed for &str {}
impl IntoDownloadSealed for &String {}
impl IntoDownloadSealed for DownloadConfig {}

impl IntoDownload for String {
    fn into_download_config(self) -> Result<DownloadConfig, HttpError> {
        Ok(DownloadConfig::new(self))
    }
}

impl IntoDownload for &str {
    fn into_download_config(self) -> Result<DownloadConfig, HttpError> {
        Ok(DownloadConfig::new(self))
    }
}

impl IntoDownload for &String {
    fn into_download_config(self) -> Result<DownloadConfig, HttpError> {
        Ok(DownloadConfig::new(self.clone()))
    }
}

impl IntoDownload for DownloadConfig {
    fn into_download_config(self) -> Result<DownloadConfig, HttpError> {
        Ok(self)
    }
}
