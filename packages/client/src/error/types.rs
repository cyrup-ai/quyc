use std::error::Error as StdError;
use std::fmt;
use std::time::Duration;

/// A Result alias where the Err case is `hyper::Error`.
pub type Result<T> = std::result::Result<T, Error>;

/// Represents errors that can occur handling HTTP streams.
#[derive(Clone)]
pub struct Error {
    pub inner: Box<Inner>,
}

pub struct Inner {
    pub kind: Kind,
    pub source: Option<Box<dyn StdError + Send + Sync>>,
    pub url: Option<url::Url>,
}

impl Clone for Inner {
    fn clone(&self) -> Self {
        Inner {
            kind: self.kind.clone(),
            source: None, // Cannot clone trait objects, so we lose the source
            url: self.url.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Kind {
    Builder,
    Request,
    Redirect,
    #[cfg(not(target_arch = "wasm32"))]
    Status(crate::StatusCode, Option<hyper::ext::ReasonPhrase>),
    #[cfg(target_arch = "wasm32")]
    Status(crate::StatusCode),
    Body,
    Decode,
    Upgrade,
    /// Connection/connector creation failures
    Connect,
    /// Request or response timeout
    Timeout,
    /// Payload exceeds maximum size limit
    PayloadTooLarge,
    /// Stream processing error
    Stream,
    /// Compression/decompression errors
    Compression,
    /// Partition-specific errors for download operations
    Partition(PartitionError),
}

/// Partition-specific error variants for download operations
#[derive(Debug, Clone)]
pub enum PartitionError {
    /// Server doesn't support Range requests
    RangeNotSupported {
        url: String,
        fallback_available: bool,
    },
    /// Partition corruption detected
    CorruptedPartition {
        partition_index: u8,
        corruption_type: CorruptionType,
        recovery_action: CorruptionAction,
    },
    /// Stale download detected (`ETag` mismatch)
    StaleDownload {
        expected_etag: String,
        actual_etag: String,
        age: Duration,
    },
    /// Partition count adjustment failed
    PartitionAdjustmentFailed {
        old_count: usize,
        new_count: usize,
        reason: String,
    },
    /// Resume validation failed
    ResumeValidationFailed {
        reason: String,
        recommended_action: String,
    },
    /// Integrity check failed
    IntegrityCheckFailed {
        partition_index: u8,
        checksum_expected: Option<String>,
        checksum_actual: Option<String>,
        reason: String,
    },
    /// Server capability detection failed
    CapabilityDetectionFailed {
        url: String,
        detection_type: String,
        error: String,
    },
}

/// Types of corruption detected in partitions
#[derive(Debug, Clone)]
pub enum CorruptionType {
    SizeExceeded,
    ETagMismatch,
    ChecksumFailure,
    FileNotFound,
    DataCorruption,
    ReadError,
}

/// Recovery actions for partition errors
#[derive(Debug, Clone)]
pub enum CorruptionAction {
    TruncateAndRetry,
    StartFresh,
    RetryPartition,
    Continue,
    ManualIntervention,
}

impl Error {
    pub fn new(kind: Kind) -> Error {
        Error {
            inner: Box::new(Inner {
                kind,
                source: None,
                url: None,
            }),
        }
    }

    pub fn builder<E: std::fmt::Display>(source: E) -> Error {
        Error::new(Kind::Builder).with(std::io::Error::other(source.to_string()))
    }

    pub fn redirect<E: std::fmt::Display>(source: E) -> Error {
        Error::new(Kind::Redirect).with(std::io::Error::other(source.to_string()))
    }

    pub fn url_error<E: std::fmt::Display>(source: E) -> Error {
        Error::new(Kind::Request).with(std::io::Error::other(source.to_string()))
    }

    #[must_use = "Error builder methods return a new Error and should be used"]
    pub fn with<E: Into<Box<dyn StdError + Send + Sync>>>(mut self, source: E) -> Error {
        self.inner.source = Some(source.into());
        self
    }

    #[must_use]
    pub fn with_url(mut self, url: url::Url) -> Self {
        // Store URL context for better error reporting and debugging
        let mut inner = (*self.inner).clone();
        inner.url = Some(url);
        self.inner = Box::new(inner);
        self
    }

    /// Get the error kind
    #[must_use]
    pub fn kind(&self) -> &Kind {
        &self.inner.kind
    }

    /// Get the URL associated with this error, if any
    #[must_use]
    pub fn url(&self) -> Option<&url::Url> {
        self.inner.url.as_ref()
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("quyc::Error");

        f.field("kind", &self.inner.kind);

        if let Some(ref source) = self.inner.source {
            f.field("source", source);
        }

        if let Some(ref url) = self.inner.url {
            f.field("url", url);
        }

        f.finish()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.inner.kind {
            Kind::Builder => f.write_str("builder error"),
            Kind::Request => f.write_str("error sending request"),
            Kind::Body => f.write_str("request or response body error"),
            Kind::Decode => f.write_str("error decoding response body"),
            Kind::Redirect => f.write_str("error following redirect"),
            Kind::Upgrade => f.write_str("error upgrading connection"),
            Kind::Connect => f.write_str("connection/connector creation error"),
            Kind::Timeout => f.write_str("request timeout"),
            Kind::PayloadTooLarge => f.write_str("payload too large"),
            Kind::Stream => f.write_str("stream processing error"),
            Kind::Compression => f.write_str("compression/decompression error"),
            Kind::Partition(partition_error) => write!(f, "partition error: {partition_error}"),
            #[cfg(target_arch = "wasm32")]
            Kind::Status(ref code) => {
                let prefix = if code.is_client_error() {
                    "HTTP status client error"
                } else {
                    debug_assert!(code.is_server_error());
                    "HTTP status server error"
                };
                write!(f, "{prefix} ({code})")
            }
            #[cfg(not(target_arch = "wasm32"))]
            Kind::Status(code, reason) => {
                let prefix = if code.is_client_error() {
                    "HTTP status client error"
                } else {
                    debug_assert!(code.is_server_error());
                    "HTTP status server error"
                };
                if let Some(reason) = reason {
                    write!(f, "{prefix} ({} {:?})", code.as_str(), reason)
                } else {
                    write!(f, "{prefix} ({code})")
                }
            }
        }
    }
}

impl fmt::Display for PartitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PartitionError::RangeNotSupported {
                url,
                fallback_available,
            } => {
                if *fallback_available {
                    write!(
                        f,
                        "Server at {url} doesn't support Range requests, fallback available"
                    )
                } else {
                    write!(
                        f,
                        "Server at {url} doesn't support Range requests, no fallback"
                    )
                }
            }
            PartitionError::CorruptedPartition {
                partition_index,
                corruption_type,
                recovery_action,
            } => {
                write!(
                    f,
                    "Partition {partition_index} corrupted ({corruption_type:?}), recovery: {recovery_action:?}"
                )
            }
            PartitionError::StaleDownload {
                expected_etag,
                actual_etag,
                age,
            } => {
                write!(
                    f,
                    "Stale download detected: ETag changed from '{expected_etag}' to '{actual_etag}', age: {age:?}"
                )
            }
            PartitionError::PartitionAdjustmentFailed {
                old_count,
                new_count,
                reason,
            } => {
                write!(
                    f,
                    "Failed to adjust partitions from {old_count} to {new_count}: {reason}"
                )
            }
            PartitionError::ResumeValidationFailed {
                reason,
                recommended_action,
            } => {
                write!(
                    f,
                    "Resume validation failed: {reason} (recommended: {recommended_action})"
                )
            }
            PartitionError::IntegrityCheckFailed {
                partition_index,
                checksum_expected,
                checksum_actual,
                reason,
            } => {
                if let (Some(expected), Some(actual)) = (checksum_expected, checksum_actual) {
                    write!(
                        f,
                        "Integrity check failed for partition {partition_index}: expected '{expected}', got '{actual}' ({reason})"
                    )
                } else {
                    write!(
                        f,
                        "Integrity check failed for partition {partition_index}: {reason}"
                    )
                }
            }
            PartitionError::CapabilityDetectionFailed {
                url,
                detection_type,
                error,
            } => {
                write!(
                    f,
                    "Failed to detect {detection_type} capability for {url}: {error}"
                )
            }
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.inner
            .source
            .as_ref()
            .map(|err| &**err as &(dyn StdError + 'static))
    }
}

use ystream::prelude::MessageChunk;

impl MessageChunk for Error {
    fn bad_chunk(error: String) -> Self {
        Error::new(Kind::Request).with(std::io::Error::other(error))
    }

    fn is_error(&self) -> bool {
        true // Error types are always errors
    }

    fn error(&self) -> Option<&str> {
        Some("HTTP error occurred")
    }
}

impl From<Box<dyn StdError + Send + Sync>> for Error {
    fn from(err: Box<dyn StdError + Send + Sync>) -> Self {
        Error::new(Kind::Request).with(err)
    }
}
