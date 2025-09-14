//! Trait implementations for `AutoStrategy`
//!
//! Contains implementations of `ProtocolStrategy` and additional `AutoStrategy`-specific methods.

use crate::protocols::strategy_trait::ProtocolStrategy;
use crate::http::{HttpRequest, HttpResponse};

use super::core::AutoStrategy;

impl ProtocolStrategy for AutoStrategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        self.execute_with_intelligence(request)
    }
    
    fn protocol_name(&self) -> &'static str {
        "Auto (with fallback)"
    }
    
    fn supports_push(&self) -> bool {
        // Support push if any protocol supports it (currently H2 does, H3 doesn't)
        self.h2_strategy.supports_push() || self.h3_strategy.supports_push()
    }
    
    fn max_concurrent_streams(&self) -> usize {
        // Use the higher limit between protocols
        std::cmp::max(
            self.h2_strategy.max_concurrent_streams(),
            self.h3_strategy.max_concurrent_streams()
        )
    }
}

// Additional methods specific to AutoStrategy (not part of ProtocolStrategy trait)
impl AutoStrategy {
    /// Get protocol intelligence statistics
    #[must_use] 
    pub fn intelligence_stats(&self) -> crate::protocols::intelligence::ProtocolIntelligenceStats {
        self.intelligence_manager.get_stats()
    }
    
    /// Clear protocol intelligence cache (useful for testing)
    pub fn clear_intelligence(&self) {
        self.intelligence_manager.clear_intelligence();
    }
}