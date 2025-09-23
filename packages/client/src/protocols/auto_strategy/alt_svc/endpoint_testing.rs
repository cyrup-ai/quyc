//! Alt-Svc endpoint discovery and connection testing
//!
//! Tests alternative service endpoints discovered via RFC 7838 Alt-Svc headers.

use std::sync::Arc;

use crate::http::{HttpRequest, HttpResponse};
use crate::protocols::h2::strategy::H2Strategy;
use crate::protocols::h3::strategy::H3Strategy;
use crate::protocols::intelligence::{AltSvcEndpoint, ProtocolIntelligence};
use crate::protocols::strategy_trait::ProtocolStrategy;

use super::request_creation::RequestCreator;

/// Alt-Svc endpoint testing operations
pub struct EndpointTester {
    /// Protocol intelligence for Alt-Svc management
    intelligence: Arc<ProtocolIntelligence>,
    /// Request creator for Alt-Svc endpoints
    request_creator: RequestCreator,
}

impl EndpointTester {
    /// Create new Alt-Svc endpoint tester
    #[must_use]
    pub fn new(intelligence: Arc<ProtocolIntelligence>) -> Self {
        let request_creator = RequestCreator::new();
        Self {
            intelligence,
            request_creator,
        }
    }

    /// Try Alt-Svc discovered endpoints for the domain
    ///
    /// Tests alternative service endpoints discovered via RFC 7838 Alt-Svc headers.
    /// Returns Some(response) if any Alt-Svc endpoint succeeds, None otherwise.
    pub fn try_alt_svc_endpoints(
        &self,
        domain: &str,
        original_request: &HttpRequest,
        h3_strategy: &H3Strategy,
        h2_strategy: &H2Strategy,
    ) -> Option<HttpResponse> {
        let alt_svc_endpoints = self.intelligence.get_alt_svc_endpoints_for_domain(domain);

        if alt_svc_endpoints.is_empty() {
            tracing::debug!(
                target: "quyc::protocols::auto",
                domain = %domain,
                "No Alt-Svc endpoints available for domain"
            );
            return None;
        }

        tracing::debug!(
            target: "quyc::protocols::auto",
            domain = %domain,
            endpoint_count = alt_svc_endpoints.len(),
            "Trying Alt-Svc discovered endpoints"
        );

        // Try each Alt-Svc endpoint in order
        for endpoint in alt_svc_endpoints {
            if let Some(response) = self.try_single_alt_svc_endpoint(
                &endpoint,
                original_request,
                h3_strategy,
                h2_strategy,
            ) {
                return Some(response);
            }
        }

        tracing::debug!(
            target: "quyc::protocols::auto",
            domain = %domain,
            "All Alt-Svc endpoints failed"
        );

        None
    }

    /// Try a single Alt-Svc endpoint
    ///
    /// Creates a modified request for the Alt-Svc endpoint and tests the connection.
    /// Returns Some(response) if successful, None if failed.
    fn try_single_alt_svc_endpoint(
        &self,
        endpoint: &AltSvcEndpoint,
        original_request: &HttpRequest,
        h3_strategy: &H3Strategy,
        h2_strategy: &H2Strategy,
    ) -> Option<HttpResponse> {
        let alt_svc_request = self
            .request_creator
            .create_validated_alt_svc_request(endpoint, original_request)?;
        let strategy = Self::select_strategy_for_endpoint(endpoint, h3_strategy, h2_strategy)?;
        let response = strategy.execute(alt_svc_request);
        let domain = Self::extract_domain_for_tracking(original_request)?;

        if Self::verify_connection_success(&response) {
            self.handle_successful_endpoint(endpoint, domain, &response);
            Some(response)
        } else {
            self.handle_failed_endpoint(endpoint, domain);
            None
        }
    }

    /// Select strategy based on Alt-Svc protocol
    fn select_strategy_for_endpoint<'a>(
        endpoint: &AltSvcEndpoint,
        h3_strategy: &'a H3Strategy,
        h2_strategy: &'a H2Strategy,
    ) -> Option<&'a dyn ProtocolStrategy> {
        match endpoint.protocol.as_str() {
            "h3" => Some(h3_strategy as &dyn ProtocolStrategy),
            "h2" => Some(h2_strategy as &dyn ProtocolStrategy),
            _ => {
                tracing::debug!(
                    target: "quyc::protocols::auto",
                    protocol = %endpoint.protocol,
                    "Unsupported Alt-Svc protocol, skipping endpoint"
                );
                None
            }
        }
    }

    /// Extract domain from request for intelligence tracking
    fn extract_domain_for_tracking(original_request: &HttpRequest) -> Option<&str> {
        if let Some(host) = original_request.url().host_str() {
            Some(host)
        } else {
            tracing::error!(
                target: "quyc::protocols::auto",
                "Failed to extract domain from Alt-Svc request URL: {}",
                original_request.url()
            );
            None
        }
    }

    /// Basic connection success verification (shared with connection manager)
    fn verify_connection_success(response: &HttpResponse) -> bool {
        // Simple check - in production this would use the connection manager
        !response.is_error()
    }

    /// Handle successful Alt-Svc endpoint with intelligence tracking
    fn handle_successful_endpoint(
        &self,
        endpoint: &AltSvcEndpoint,
        domain: &str,
        _response: &HttpResponse,
    ) {
        tracing::info!(
            target: "quyc::protocols::auto",
            protocol = %endpoint.protocol,
            port = endpoint.port,
            host = ?endpoint.host,
            domain = %domain,
            "Alt-Svc endpoint succeeded"
        );

        self.update_endpoint_validation_status(
            endpoint,
            domain,
            crate::protocols::intelligence::AltSvcValidationStatus::Valid,
        );

        if let Some(version) = Self::protocol_to_http_version(&endpoint.protocol) {
            self.intelligence.track_success(domain, version);
        }

        tracing::debug!(
            target: "quyc::protocols::auto",
            domain = %domain,
            protocol = %endpoint.protocol,
            port = endpoint.port,
            "Alt-Svc endpoint validation and protocol intelligence updated for success"
        );
    }

    /// Handle failed Alt-Svc endpoint with intelligence tracking
    fn handle_failed_endpoint(&self, endpoint: &AltSvcEndpoint, domain: &str) {
        tracing::debug!(
            target: "quyc::protocols::auto",
            protocol = %endpoint.protocol,
            port = endpoint.port,
            host = ?endpoint.host,
            domain = %domain,
            "Alt-Svc endpoint failed"
        );

        self.update_endpoint_validation_status(
            endpoint,
            domain,
            crate::protocols::intelligence::AltSvcValidationStatus::Invalid,
        );

        if let Some(version) = Self::protocol_to_http_version(&endpoint.protocol) {
            self.intelligence.track_failure(domain, version);
        }

        tracing::debug!(
            target: "quyc::protocols::auto",
            domain = %domain,
            protocol = %endpoint.protocol,
            port = endpoint.port,
            "Alt-Svc endpoint validation and protocol intelligence updated for failure"
        );
    }

    /// Update Alt-Svc endpoint validation status with error logging
    fn update_endpoint_validation_status(
        &self,
        endpoint: &AltSvcEndpoint,
        domain: &str,
        status: crate::protocols::intelligence::AltSvcValidationStatus,
    ) {
        if let Err(e) = self.intelligence.update_alt_svc_endpoint_validation_status(
            domain,
            &endpoint.protocol,
            endpoint.port,
            status,
        ) {
            let status_name = match status {
                crate::protocols::intelligence::AltSvcValidationStatus::Valid => "Valid",
                crate::protocols::intelligence::AltSvcValidationStatus::Invalid => "Invalid",
                _ => "Unknown",
            };
            tracing::warn!(
                target: "quyc::protocols::auto",
                domain = %domain,
                protocol = %endpoint.protocol,
                port = endpoint.port,
                status = status_name,
                error = %e,
                "Failed to update Alt-Svc endpoint validation status"
            );
        }
    }

    /// Convert protocol string to `HttpVersion` for intelligence tracking
    fn protocol_to_http_version(protocol: &str) -> Option<crate::protocols::core::HttpVersion> {
        match protocol {
            "h3" => Some(crate::protocols::core::HttpVersion::Http3),
            "h2" => Some(crate::protocols::core::HttpVersion::Http2),
            _ => {
                tracing::warn!(
                    target: "quyc::protocols::auto",
                    protocol = %protocol,
                    "Unknown Alt-Svc protocol for intelligence tracking, skipping tracking"
                );
                None
            }
        }
    }
}
