//! Utility functions for protocol intelligence cache
//!
//! This module contains helper functions and utilities used throughout
//! the protocol intelligence system.

use std::sync::atomic::AtomicUsize;
use std::time::{SystemTime, UNIX_EPOCH};

use super::types::{IntelligenceConfig, ProtocolIntelligence, ProtocolIntelligenceStats};

/// Get current timestamp in nanoseconds since `UNIX_EPOCH`
pub(crate) fn current_timestamp_nanos() -> u64 {
    let timestamp_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    u64::try_from(timestamp_nanos).unwrap_or(u64::MAX) // Clamp to u64::MAX on overflow
}

impl Default for ProtocolIntelligence {
    fn default() -> Self {
        Self::new()
    }
}

impl ProtocolIntelligence {
    /// Create new protocol intelligence cache with default configuration
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(IntelligenceConfig::default())
    }

    /// Create new protocol intelligence cache with custom configuration
    #[must_use]
    pub fn with_config(config: IntelligenceConfig) -> Self {
        Self {
            domains: std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
            stats: ProtocolIntelligenceStats {
                domains_tracked: AtomicUsize::new(0),
                cache_hits: AtomicUsize::new(0),
                cache_misses: AtomicUsize::new(0),
                protocol_discoveries: AtomicUsize::new(0),
                failed_attempts_prevented: AtomicUsize::new(0),
            },
            config,
        }
    }
}
