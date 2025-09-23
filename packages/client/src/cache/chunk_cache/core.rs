//! Core `HttpChunkCache` structure and initialization
//!
//! Provides the main `HttpChunkCache` struct with lock-free storage using crossbeam `SkipMap`
//! and atomic counters for concurrent operations.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crossbeam_skiplist::SkipMap;

use super::super::{cache_config::CacheConfig, cache_entry::CacheEntry, cache_stats::CacheStats};

/// Global cache instance for use across the HTTP client
pub static GLOBAL_CACHE: std::sync::LazyLock<Arc<HttpChunkCache>> = 
    std::sync::LazyLock::new(|| {
        let cache = Arc::new(HttpChunkCache::default());
        
        // Start background cleanup task if auto_cleanup is enabled
        if cache.config.auto_cleanup {
            let _cleanup_handle = cache.clone().start_background_cleanup();
            // Note: Handle intentionally not stored - task manages its own lifecycle
        }
        
        cache
    });

/// Lock-free HTTP chunk cache using crossbeam skiplist
#[derive(Debug)]
pub struct HttpChunkCache {
    /// Main cache storage (key -> entry)
    pub(super) entries: SkipMap<String, CacheEntry>,
    /// Configuration
    pub(super) config: CacheConfig,
    /// Current memory usage estimate
    pub(super) memory_usage: AtomicU64,
    /// Entry count
    pub(super) entry_count: AtomicU64,
    /// Cache statistics
    pub(super) stats: CacheStats,
    /// Cleanup task running flag
    pub(super) cleanup_running: AtomicBool,
}

impl HttpChunkCache {
    /// Create new chunk cache with configuration
    #[must_use] 
    pub fn new(config: CacheConfig) -> Self {
        Self {
            entries: SkipMap::new(),
            config,
            memory_usage: AtomicU64::new(0),
            entry_count: AtomicU64::new(0),
            stats: CacheStats::default(),
            cleanup_running: AtomicBool::new(false),
        }
    }

    /// Get cache statistics
    pub fn stats(&self) -> &CacheStats {
        &self.stats
    }

    /// Get current cache size information
    pub fn size_info(&self) -> (usize, u64, f64) {
        let entry_count = self.entry_count.load(Ordering::Relaxed);
        let entries = usize::try_from(entry_count).unwrap_or_else(|_| {
            tracing::warn!("Entry count {} exceeds usize::MAX, clamping to maximum", entry_count);
            usize::MAX
        });
        let memory = self.memory_usage.load(Ordering::Relaxed);
        #[allow(clippy::cast_precision_loss)]
        let memory_pct = (memory as f64 / self.config.max_memory_bytes as f64) * 100.0;

        (entries, memory, memory_pct)
    }

    /// Clear all cached entries
    pub fn clear(&self) {
        self.entries.clear();
        self.entry_count.store(0, Ordering::Relaxed);
        self.memory_usage.store(0, Ordering::Relaxed);
    }

    /// Start background cleanup task using weak reference pattern
    ///
    /// # Errors
    ///
    /// Returns an error if the global runtime is not available or if spawning the cleanup task fails.
    pub fn start_background_cleanup(self: Arc<Self>) -> Result<tokio::task::JoinHandle<()>, &'static str> {
        if !self.config.auto_cleanup {
            return crate::runtime::GlobalRuntime::spawn(async {}); // No-op task
        }
        
        let cache_weak = std::sync::Arc::downgrade(&self);
        let interval_duration = self.config.cleanup_interval;
        
        crate::runtime::GlobalRuntime::spawn(async move {
            use tokio::time::{interval, MissedTickBehavior};
            
            let mut interval = interval(interval_duration);
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            
            loop {
                interval.tick().await;
                
                if let Some(cache) = cache_weak.upgrade() {
                    let start = std::time::Instant::now();
                    cache.cleanup_expired();
                    let elapsed = start.elapsed();
                    
                    tracing::debug!(
                        target: "quyc::cache::cleanup",
                        elapsed_ms = elapsed.as_millis(),
                        "Background cache cleanup completed"
                    );
                } else {
                    tracing::info!(
                        target: "quyc::cache::cleanup", 
                        "Cache dropped, stopping cleanup task"
                    );
                    break;
                }
            }
        })
    }
}

impl Default for HttpChunkCache {
    fn default() -> Self {
        Self::new(CacheConfig::default())
    }
}
