//! Per-domain protocol capabilities management
//!
//! This module provides domain-specific protocol tracking, success/failure
//! history, and Alt-Svc endpoint management capabilities.

use std::sync::atomic::Ordering;
use std::time::SystemTime;

use crate::protocols::core::HttpVersion;

use super::types::{DomainCapabilities, AltSvcEndpoint, IntelligenceConfig};

impl DomainCapabilities {
    /// Track successful protocol usage
    pub fn track_success(&self, protocol: HttpVersion) {
        self.get_protocol_support(protocol).mark_supported();
        
        // Update last successful protocol
        if let Ok(mut last_successful) = self.last_successful_protocol.write() {
            *last_successful = Some(protocol);
        }
        
        // Update last updated timestamp
        if let Ok(mut last_updated) = self.last_updated.write() {
            *last_updated = SystemTime::now();
        }
    }

    /// Track failed protocol attempt
    pub fn track_failure(&self, protocol: HttpVersion) {
        self.get_protocol_support(protocol).mark_not_supported();
        
        // Update last updated timestamp
        if let Ok(mut last_updated) = self.last_updated.write() {
            *last_updated = SystemTime::now();
        }
    }

    /// Get preferred protocol order based on historical success
    pub fn get_preferred_protocols(&self) -> Vec<HttpVersion> {
        let mut protocols = vec![
            (HttpVersion::Http3, self.h3_support.success_rate()),
            (HttpVersion::Http2, self.h2_support.success_rate()),
        ];

        // Sort by success rate (descending)
        protocols.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        protocols.into_iter().map(|(version, _)| version).collect()
    }

    /// Check if protocol should be retried based on failure history
    #[must_use]
    pub fn should_retry_protocol(&self, protocol: HttpVersion, config: &IntelligenceConfig) -> bool {
        let support = self.get_protocol_support(protocol);
        
        // If protocol is known to be supported, always retry
        if let Some(true) = support.is_supported() {
            return true;
        }

        // If protocol is known to be unsupported, check retry conditions
        if let Some(false) = support.is_supported() {
            let failure_count = support.failure_count.load(Ordering::Relaxed);
            
            // If we haven't reached minimum attempts threshold, allow retry
            if failure_count < config.min_attempts_for_failure {
                return true;
            }
            
            // Check if enough time has passed since last failure
            return support.can_retry_after_failure(config.retry_after_failure);
        }

        // Protocol support is unknown, allow attempt
        true
    }
    
    /// Update Alt-Svc endpoints from RFC 7838 header value
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - Alt-Svc header parsing fails due to invalid format
    /// - `RwLock` is poisoned and cannot be acquired
    /// - Endpoint validation fails during parsing
    pub fn update_alt_svc_endpoints(&self, alt_svc_header: &str) -> Result<(), String> {
        let endpoints = Self::parse_alt_svc_header(alt_svc_header)?;
        
        let mut alt_svc_map = match self.alt_svc_endpoints.write() {
            Ok(guard) => guard,
            Err(poisoned) => {
                tracing::error!(
                    target: "quyc::protocols::intelligence",
                    domain = %self.domain,
                    "Alt-Svc endpoints mutex poisoned, recovering"
                );
                poisoned.into_inner()
            }
        };
        
        for endpoint in endpoints {
            let key = format!("{}:{}", endpoint.protocol, endpoint.port);
            alt_svc_map.insert(key, endpoint);
        }
        
        // Update last updated timestamp
        if let Ok(mut last_updated) = self.last_updated.write() {
            *last_updated = SystemTime::now();
        }
        
        Ok(())
    }
    
    /// Get all valid (non-expired, validated) Alt-Svc endpoints
    pub fn get_valid_alt_svc_endpoints(&self) -> Vec<AltSvcEndpoint> {
        let alt_svc_map = match self.alt_svc_endpoints.read() {
            Ok(guard) => guard,
            Err(_poisoned) => {
                tracing::error!(
                    target: "quyc::protocols::intelligence",
                    domain = %self.domain,
                    "Alt-Svc endpoints read mutex poisoned, returning empty"
                );
                return Vec::new();
            }
        };
        
        alt_svc_map
            .values()
            .filter(|endpoint| endpoint.is_valid())
            .cloned()
            .collect()
    }
}