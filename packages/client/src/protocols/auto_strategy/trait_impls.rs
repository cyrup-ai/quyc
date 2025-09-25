//! Trait implementations for `AutoStrategy`
//!
//! Contains implementations of `ProtocolStrategy` and additional `AutoStrategy`-specific methods.

use crate::http::{HttpRequest, HttpResponse};
use crate::protocols::strategy_trait::ProtocolStrategy;

use super::core::AutoStrategy;

impl ProtocolStrategy for AutoStrategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        tracing::info!(
            target: "quyc::protocols::auto_strategy",
            url = %request.url(),
            method = %request.method(),
            "AutoStrategy: execute method called"
        );
        
        let response = self.execute_with_intelligence(request);
        
        tracing::info!(
            target: "quyc::protocols::auto_strategy",
            status = response.status(),
            "AutoStrategy: execute completed"
        );
        
        response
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
            self.h3_strategy.max_concurrent_streams(),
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
