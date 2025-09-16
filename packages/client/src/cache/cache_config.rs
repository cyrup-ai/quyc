//! Cache configuration and preset policies
//!
//! Provides `CacheConfig` for configuring cache behavior including
//! memory limits, TTL settings, and cleanup intervals.

use std::time::Duration;

/// Cache configuration and limits
#[derive(Debug, Clone)]
pub struct CacheConfig {
    /// Maximum number of entries in cache
    pub max_entries: usize,
    /// Maximum memory usage in bytes
    pub max_memory_bytes: u64,
    /// Default TTL for entries without explicit expiration
    pub default_ttl: Duration,
    /// Enable automatic cleanup of expired entries
    pub auto_cleanup: bool,
    /// Cleanup interval
    pub cleanup_interval: Duration,
    /// Maximum TTL cap to prevent abuse (RFC 9111 best practice)
    pub max_ttl: Duration,
    /// Minimum TTL for entries without explicit expiration  
    pub min_ttl: Duration,
    /// Use heuristic TTL based on Last-Modified (RFC 9111 Section 4.2.2)
    pub enable_heuristic_ttl: bool,
    /// Heuristic TTL factor: (Date - Last-Modified) * factor
    pub heuristic_ttl_factor: f64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            max_entries: 1000,
            max_memory_bytes: 100 * 1024 * 1024,     // 100MB
            default_ttl: Duration::from_secs(3600),  // ✅ 1 hour default TTL
            auto_cleanup: true,                      // ✅ Enable by default
            cleanup_interval: Duration::from_secs(300), // ✅ 5 minute cleanup
            max_ttl: Duration::from_secs(86400),           // 24 hour max
            min_ttl: Duration::from_secs(60),              // 1 minute min  
            enable_heuristic_ttl: false,                   // Conservative default
            heuristic_ttl_factor: 0.1,                     // RFC 9111 recommendation
        }
    }
}

impl CacheConfig {
    /// Create aggressive caching configuration
    #[must_use] 
    pub fn aggressive() -> Self {
        Self {
            max_entries: 5000,
            max_memory_bytes: 500 * 1024 * 1024,    // 500MB
            default_ttl: Duration::from_secs(3600), // 1 hour
            auto_cleanup: true,
            cleanup_interval: Duration::from_secs(30),
            max_ttl: Duration::from_secs(86400 * 7),       // 7 days max
            min_ttl: Duration::from_secs(30),              // 30 seconds min  
            enable_heuristic_ttl: true,                    // Enable for aggressive
            heuristic_ttl_factor: 0.2,                     // Higher factor
        }
    }

    /// Create conservative caching configuration
    #[must_use] 
    pub fn conservative() -> Self {
        Self {
            max_entries: 200,
            max_memory_bytes: 20 * 1024 * 1024,   // 20MB
            default_ttl: Duration::from_secs(60), // 1 minute
            auto_cleanup: true,
            cleanup_interval: Duration::from_secs(120), // 2 minutes
            max_ttl: Duration::from_secs(3600),            // 1 hour max
            min_ttl: Duration::from_secs(30),              // 30 seconds min  
            enable_heuristic_ttl: false,                   // Disabled for conservative
            heuristic_ttl_factor: 0.05,                    // Lower factor
        }
    }

    /// Create no-cache configuration (disabled caching)
    #[must_use] 
    pub fn no_cache() -> Self {
        Self {
            max_entries: 0,
            max_memory_bytes: 0,
            default_ttl: Duration::ZERO,
            auto_cleanup: false,
            cleanup_interval: Duration::MAX,
            max_ttl: Duration::ZERO,                       // No TTL cap needed
            min_ttl: Duration::ZERO,                       // No min TTL  
            enable_heuristic_ttl: false,                   // Disabled
            heuristic_ttl_factor: 0.0,                     // No factor
        }
    }
}
