//! Protocol intelligence management and tracking operations
//!
//! Handles success/failure tracking, domain learning, and intelligence statistics.

use std::sync::Arc;

use crate::protocols::intelligence::ProtocolIntelligence;
use crate::protocols::core::HttpVersion;

/// Intelligence management operations for `AutoStrategy`
pub struct IntelligenceManager {
    /// Protocol intelligence for tracking and learning
    intelligence: Arc<ProtocolIntelligence>,
}

impl IntelligenceManager {
    /// Create new intelligence manager
    #[must_use]
    pub fn new(intelligence: Arc<ProtocolIntelligence>) -> Self {
        Self { intelligence }
    }
    
    /// Track successful protocol usage for domain learning
    pub fn track_success(&self, domain: &str, protocol: HttpVersion) {
        self.intelligence.track_success(domain, protocol);
        
        tracing::trace!(
            target: "quyc::protocols::auto::intelligence",
            domain = %domain,
            protocol = ?protocol,
            "Tracked successful protocol usage"
        );
    }
    
    /// Track failed protocol usage for domain learning
    pub fn track_failure(&self, domain: &str, protocol: HttpVersion) {
        self.intelligence.track_failure(domain, protocol);
        
        tracing::trace!(
            target: "quyc::protocols::auto::intelligence",
            domain = %domain,
            protocol = ?protocol,
            "Tracked failed protocol usage"
        );
    }
    
    /// Get protocol intelligence statistics
    #[must_use]
    pub fn get_stats(&self) -> crate::protocols::intelligence::ProtocolIntelligenceStats {
        self.intelligence.stats()
    }
    
    /// Clear protocol intelligence cache (useful for testing)
    pub fn clear_intelligence(&self) {
        self.intelligence.clear();
        
        tracing::debug!(
            target: "quyc::protocols::auto::intelligence",
            "Cleared protocol intelligence cache"
        );
    }
    
    /// Get preferred protocol for domain
    #[must_use]
    pub fn get_preferred_protocol(&self, domain: &str) -> HttpVersion {
        self.intelligence.get_preferred_protocol(domain)
    }
    
    /// Check if protocol should be retried for domain
    #[must_use]
    pub fn should_retry_protocol(&self, domain: &str, protocol: HttpVersion) -> bool {
        self.intelligence.should_retry_protocol(domain, protocol)
    }
}