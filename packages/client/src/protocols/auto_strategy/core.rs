//! Core `AutoStrategy` structure and main execution logic
//!
//! Contains the main `AutoStrategy` struct definition and fundamental execution logic
//! for intelligent protocol selection with fallback support.

use std::sync::Arc;

use crate::http::{HttpRequest, HttpResponse};
use crate::protocols::core::HttpVersion;
use crate::protocols::h2::strategy::H2Strategy;
use crate::protocols::h3::strategy::H3Strategy;
use crate::protocols::intelligence::ProtocolIntelligence;
use crate::protocols::strategy::ProtocolConfigs;
use crate::protocols::strategy_trait::ProtocolStrategy;

use super::alt_svc::{EndpointTester, HeaderProcessor};
use super::connection::ConnectionManager;
use super::intelligence::IntelligenceManager;

/// Auto-selecting Protocol Strategy with Fallback
///
/// Uses `ProtocolIntelligence` to learn domain capabilities and automatically
/// selects the best protocol based on historical success/failure data.
pub struct AutoStrategy {
    /// HTTP/3 strategy
    pub(super) h3_strategy: H3Strategy,
    /// HTTP/2 strategy
    pub(super) h2_strategy: H2Strategy,
    /// Protocol preference order
    pub(super) prefer: Vec<HttpVersion>,
    /// Protocol intelligence cache for learning domain capabilities
    pub(super) intelligence: Arc<ProtocolIntelligence>,
    /// Connection management operations
    pub(super) connection_manager: ConnectionManager,
    /// Alt-Svc header processing operations
    pub(super) alt_svc_header_processor: HeaderProcessor,
    /// Alt-Svc endpoint testing operations
    pub(super) alt_svc_endpoint_tester: EndpointTester,
    /// Intelligence management operations
    pub(super) intelligence_manager: IntelligenceManager,
}

impl AutoStrategy {
    /// Create a new auto strategy with preference order
    #[must_use]
    pub fn new(prefer: Vec<HttpVersion>, configs: &ProtocolConfigs) -> Self {
        let intelligence = Arc::new(ProtocolIntelligence::new());

        Self {
            h3_strategy: H3Strategy::new(configs.h3.clone()),
            h2_strategy: H2Strategy::new(configs.h2.clone()),
            prefer,
            intelligence: intelligence.clone(),
            connection_manager: ConnectionManager::new(intelligence.clone()),
            alt_svc_header_processor: HeaderProcessor::new(intelligence.clone()),
            alt_svc_endpoint_tester: EndpointTester::new(intelligence.clone()),
            intelligence_manager: IntelligenceManager::new(intelligence),
        }
    }

    /// Extract domain from request URL
    pub(super) fn extract_domain(request: &HttpRequest) -> String {
        request.url().host_str().unwrap_or("localhost").to_string()
    }

    /// Choose strategy based on protocol
    pub(super) fn get_strategy(&self, protocol: HttpVersion) -> &dyn ProtocolStrategy {
        tracing::info!(
            "AutoStrategy: get_strategy called for protocol: {:?}",
            protocol
        );
        match protocol {
            HttpVersion::Http3 => {
                tracing::info!("AutoStrategy: Returning H3 strategy");
                &self.h3_strategy
            }
            HttpVersion::Http2 => {
                tracing::info!("AutoStrategy: Returning H2 strategy");
                &self.h2_strategy
            }
        }
    }

    /// Execute request with intelligent protocol selection and learning
    pub fn execute_with_intelligence(&self, request: HttpRequest) -> HttpResponse {
        let domain = Self::extract_domain(&request);

        tracing::info!(
            target: "quyc::protocols::auto",
            domain = %domain,
            method = %request.method(),
            url = %request.url(),
            "AutoStrategy: Starting intelligent protocol selection"
        );

        // Check if we should skip HTTP/3 entirely for this request
        if self.connection_manager.should_skip_http3(&request) {
            tracing::info!(
                target: "quyc::protocols::auto",
                domain = %domain,
                "AutoStrategy: Skipping HTTP/3, using HTTP/2 directly"
            );
            let response = self.h2_strategy.execute(request);
            tracing::info!(
                target: "quyc::protocols::auto", 
                domain = %domain,
                status = response.status(),
                "AutoStrategy: HTTP/2 direct execution completed"
            );
            return response;
        }

        // Get intelligent protocol preference for this domain
        let preferred_protocol = self.intelligence.get_preferred_protocol(&domain);

        tracing::info!(
            target: "quyc::protocols::auto",
            domain = %domain,
            preferred_protocol = ?preferred_protocol,
            "AutoStrategy: Selected protocol based on domain intelligence"
        );

        // Try preferred protocol first
        tracing::debug!(
            target: "quyc::protocols::auto",
            domain = %domain,
            preferred_protocol = ?preferred_protocol,
            "AutoStrategy: Trying primary protocol"
        );
        
        let (primary_response, is_success) = self.try_primary_protocol(&request, &domain, preferred_protocol);
        
        if is_success {
            tracing::info!(
                target: "quyc::protocols::auto",
                domain = %domain,
                preferred_protocol = ?preferred_protocol,
                status = primary_response.status(),
                "AutoStrategy: Primary protocol succeeded"
            );
            return primary_response;
        }

        tracing::warn!(
            target: "quyc::protocols::auto",
            domain = %domain,
            preferred_protocol = ?preferred_protocol, 
            status = primary_response.status(),
            "AutoStrategy: Primary protocol failed, trying alternatives"
        );

        // Try Alt-Svc discovered endpoints before fallback protocol
        if let Some(alt_svc_response) = self.alt_svc_endpoint_tester.try_alt_svc_endpoints(
            &domain,
            &request,
            &self.h3_strategy,
            &self.h2_strategy,
        ) {
            tracing::info!(
                target: "quyc::protocols::auto",
                domain = %domain,
                failed_protocol = ?preferred_protocol,
                "Alt-Svc endpoint succeeded, using discovered service"
            );
            return alt_svc_response;
        }

        // Try fallback protocol
        if let Some(fallback_response) = self.try_fallback_protocol(&request, &domain, preferred_protocol) {
            tracing::info!(
                target: "quyc::protocols::auto",
                domain = %domain,
                status = fallback_response.status(),
                "AutoStrategy: Fallback protocol succeeded"
            );
            return fallback_response;
        }

        // No suitable fallback available
        tracing::error!(
            target: "quyc::protocols::auto",
            domain = %domain,
            protocol = ?preferred_protocol,
            status = primary_response.status(),
            "AutoStrategy: No fallback protocol available, returning primary response"
        );

        primary_response
    }

    /// Try primary protocol and handle success/failure tracking
    fn try_primary_protocol(
        &self,
        request: &HttpRequest,
        domain: &str,
        preferred_protocol: HttpVersion,
    ) -> (HttpResponse, bool) {
        let primary_strategy = self.get_strategy(preferred_protocol);
        let primary_response = primary_strategy.execute(request.clone());

        let is_success = self
            .connection_manager
            .verify_connection_success(&primary_response);

        if is_success {
            // Track success for learning
            self.intelligence_manager
                .track_success(domain, preferred_protocol);

            // Extract and process Alt-Svc header for future protocol discovery
            self.alt_svc_header_processor
                .extract_and_process_alt_svc(domain, &primary_response);

            tracing::debug!(
                target: "quyc::protocols::auto",
                domain = %domain,
                protocol = ?preferred_protocol,
                "Protocol succeeded, tracking success"
            );
        } else {
            // Primary protocol failed, track failure
            self.intelligence_manager
                .track_failure(domain, preferred_protocol);

            tracing::debug!(
                target: "quyc::protocols::auto",
                domain = %domain,
                failed_protocol = ?preferred_protocol,
                "Protocol failed, trying Alt-Svc endpoints and fallback"
            );
        }

        (primary_response, is_success)
    }

    /// Try fallback protocol if intelligence suggests it
    fn try_fallback_protocol(
        &self,
        request: &HttpRequest,
        domain: &str,
        preferred_protocol: HttpVersion,
    ) -> Option<HttpResponse> {
        let fallback_protocol = match preferred_protocol {
            HttpVersion::Http3 => HttpVersion::Http2,
            HttpVersion::Http2 => HttpVersion::Http3, // Reverse fallback
        };

        // Only try fallback if intelligence suggests we should
        if !self
            .intelligence
            .should_retry_protocol(domain, fallback_protocol)
        {
            return None;
        }

        tracing::info!(
            "AutoStrategy: Trying fallback protocol {:?} for domain {}",
            fallback_protocol,
            domain
        );
        let fallback_strategy = self.get_strategy(fallback_protocol);
        tracing::info!("AutoStrategy: Executing fallback strategy");
        let fallback_response = fallback_strategy.execute(request.clone());

        if self
            .connection_manager
            .verify_connection_success(&fallback_response)
        {
            // Track fallback success
            self.intelligence_manager
                .track_success(domain, fallback_protocol);

            // Extract Alt-Svc header from successful fallback response
            self.alt_svc_header_processor
                .extract_and_process_alt_svc(domain, &fallback_response);

            tracing::info!(
                target: "quyc::protocols::auto",
                domain = %domain,
                failed_protocol = ?preferred_protocol,
                successful_protocol = ?fallback_protocol,
                "Fallback protocol succeeded, domain learned"
            );

            Some(fallback_response)
        } else {
            // Track fallback failure too
            self.intelligence_manager
                .track_failure(domain, fallback_protocol);

            tracing::warn!(
                target: "quyc::protocols::auto",
                domain = %domain,
                primary_protocol = ?preferred_protocol,
                fallback_protocol = ?fallback_protocol,
                "Both protocols failed for domain"
            );

            Some(fallback_response)
        }
    }
}
