//! Core types and configurations for protocol intelligence cache
//!
//! This module contains the foundational data structures and configurations
//! used throughout the protocol intelligence system.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use crate::protocols::core::HttpVersion;

/// Domain protocol intelligence cache with atomic operations for lock-free access
///
/// Tracks protocol capabilities, success/failure rates, and last attempt timestamps
/// for each domain to enable intelligent protocol selection and prevent retrying
/// failed protocols.
#[derive(Debug)]
pub struct ProtocolIntelligence {
    /// Domain capability cache with atomic access
    pub(super) domains: Arc<RwLock<HashMap<String, Arc<DomainCapabilities>>>>,
    /// Global statistics for cache performance
    pub(super) stats: ProtocolIntelligenceStats,
    /// Cache configuration
    pub(super) config: IntelligenceConfig,
}

/// Per-domain protocol capabilities with atomic tracking
#[derive(Debug)]
pub struct DomainCapabilities {
    /// Domain name
    pub domain: String,
    /// HTTP/3 support tracking
    pub h3_support: AtomicProtocolSupport,
    /// HTTP/2 support tracking
    pub h2_support: AtomicProtocolSupport,
    /// HTTP/1.1 support tracking (always assumed available)
    pub h1_support: AtomicProtocolSupport,
    /// Alt-Svc discovered endpoints
    pub alt_svc_endpoints: Arc<RwLock<HashMap<String, AltSvcEndpoint>>>,
    /// Last successful protocol used
    pub last_successful_protocol: Arc<RwLock<Option<HttpVersion>>>,
    /// Domain discovery timestamp
    pub discovered_at: SystemTime,
    /// Last update timestamp
    pub last_updated: Arc<RwLock<SystemTime>>,
}

/// Atomic protocol support tracking
#[derive(Debug)]
pub struct AtomicProtocolSupport {
    /// Whether protocol is supported (None=unknown, Some(true)=supported, Some(false)=not supported)
    pub is_supported: AtomicBool,
    /// Whether support status is known
    pub is_known: AtomicBool,
    /// Success count
    pub success_count: AtomicUsize,
    /// Failure count
    pub failure_count: AtomicUsize,
    /// Last attempt timestamp (nanoseconds since `UNIX_EPOCH`)
    pub last_attempt: AtomicU64,
    /// Last success timestamp (nanoseconds since `UNIX_EPOCH`)
    pub last_success: AtomicU64,
}

/// Global protocol intelligence statistics
#[derive(Debug)]
pub struct ProtocolIntelligenceStats {
    /// Total domains tracked
    pub domains_tracked: AtomicUsize,
    /// Cache hits
    pub cache_hits: AtomicUsize,
    /// Cache misses
    pub cache_misses: AtomicUsize,
    /// Protocol discoveries
    pub protocol_discoveries: AtomicUsize,
    /// Failed protocol attempts prevented
    pub failed_attempts_prevented: AtomicUsize,
}

/// Configuration for protocol intelligence cache
#[derive(Debug, Clone)]
pub struct IntelligenceConfig {
    /// Maximum domains to track in cache
    pub max_domains: usize,
    /// Time before retrying a failed protocol
    pub retry_after_failure: Duration,
    /// Time before considering cached data stale
    pub cache_expiry: Duration,
    /// Minimum attempts before marking protocol as unsupported
    pub min_attempts_for_failure: usize,
}

impl Default for IntelligenceConfig {
    fn default() -> Self {
        Self {
            max_domains: 10000,
            retry_after_failure: Duration::from_secs(300), // 5 minutes
            cache_expiry: Duration::from_secs(3600),       // 1 hour
            min_attempts_for_failure: 3,
        }
    }
}

/// Alt-Svc endpoint validation status
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AltSvcValidationStatus {
    /// Endpoint not yet tested
    Unknown,
    /// Endpoint successfully validated
    Valid,
    /// Endpoint failed validation
    Invalid,
    /// Endpoint expired per max-age
    Expired,
}

/// Alt-Svc discovered endpoint with RFC 7838 compliance
#[derive(Debug, Clone)]
pub struct AltSvcEndpoint {
    /// Protocol identifier ("h3", "h2", etc.)
    pub protocol: String,
    /// Alternative host (None means same host as original)
    pub host: Option<String>,
    /// Alternative port
    pub port: u16,
    /// Max age in seconds from Alt-Svc header
    pub max_age: Duration,
    /// When this endpoint was discovered
    pub discovered_at: SystemTime,
    /// Last successful validation timestamp
    pub last_validated: Option<SystemTime>,
    /// Current validation status
    pub validation_status: AltSvcValidationStatus,
}

impl AltSvcEndpoint {
    /// Check if endpoint has expired based on `max_age`
    #[must_use]
    pub fn is_expired(&self) -> bool {
        match self.discovered_at.elapsed() {
            Ok(elapsed) => elapsed > self.max_age,
            Err(_) => true, // Clock issues, consider expired
        }
    }

    /// Check if endpoint is currently valid for use
    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.is_expired() && self.validation_status == AltSvcValidationStatus::Valid
    }

    /// Update validation status
    pub fn set_validation_status(&mut self, status: AltSvcValidationStatus) {
        self.validation_status = status;
        if status == AltSvcValidationStatus::Valid {
            self.last_validated = Some(SystemTime::now());
        }
    }
}

impl Default for AtomicProtocolSupport {
    fn default() -> Self {
        Self::new()
    }
}

impl AtomicProtocolSupport {
    /// Create new atomic protocol support tracker
    #[must_use]
    pub fn new() -> Self {
        Self {
            is_supported: AtomicBool::new(false),
            is_known: AtomicBool::new(false),
            success_count: AtomicUsize::new(0),
            failure_count: AtomicUsize::new(0),
            last_attempt: AtomicU64::new(0),
            last_success: AtomicU64::new(0),
        }
    }
}

impl DomainCapabilities {
    /// Create new domain capabilities tracker
    #[must_use]
    pub fn new(domain: String) -> Self {
        Self {
            domain,
            h3_support: AtomicProtocolSupport::new(),
            h2_support: AtomicProtocolSupport::new(),
            h1_support: AtomicProtocolSupport::new(),
            alt_svc_endpoints: Arc::new(RwLock::new(HashMap::new())),
            last_successful_protocol: Arc::new(RwLock::new(None)),
            discovered_at: SystemTime::now(),
            last_updated: Arc::new(RwLock::new(SystemTime::now())),
        }
    }

    /// Get protocol support for specific version
    pub fn get_protocol_support(&self, version: HttpVersion) -> &AtomicProtocolSupport {
        match version {
            HttpVersion::Http3 => &self.h3_support,
            HttpVersion::Http2 => &self.h2_support,
        }
    }
}

impl Clone for ProtocolIntelligenceStats {
    fn clone(&self) -> Self {
        use std::sync::atomic::Ordering;

        Self {
            domains_tracked: AtomicUsize::new(self.domains_tracked.load(Ordering::Relaxed)),
            cache_hits: AtomicUsize::new(self.cache_hits.load(Ordering::Relaxed)),
            cache_misses: AtomicUsize::new(self.cache_misses.load(Ordering::Relaxed)),
            protocol_discoveries: AtomicUsize::new(
                self.protocol_discoveries.load(Ordering::Relaxed),
            ),
            failed_attempts_prevented: AtomicUsize::new(
                self.failed_attempts_prevented.load(Ordering::Relaxed),
            ),
        }
    }
}
