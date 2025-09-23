//! Main protocol intelligence cache operations
//!
//! This module provides the primary interface for the protocol intelligence
//! cache, including domain management, statistics tracking, and Alt-Svc integration.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use crate::protocols::core::HttpVersion;

use super::types::{
    AltSvcEndpoint, AltSvcValidationStatus, DomainCapabilities, ProtocolIntelligence,
    ProtocolIntelligenceStats,
};

impl ProtocolIntelligence {
    /// Track successful protocol usage for domain
    pub fn track_success(&self, domain: &str, protocol: HttpVersion) {
        let capabilities = self.get_or_create_domain_capabilities(domain);
        capabilities.track_success(protocol);
        self.stats
            .protocol_discoveries
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Track failed protocol attempt for domain
    pub fn track_failure(&self, domain: &str, protocol: HttpVersion) {
        let capabilities = self.get_or_create_domain_capabilities(domain);
        capabilities.track_failure(protocol);
    }

    /// Get preferred protocol for domain based on historical data
    pub fn get_preferred_protocol(&self, domain: &str) -> HttpVersion {
        if let Some(capabilities) = self.get_domain_capabilities(domain) {
            self.stats.cache_hits.fetch_add(1, Ordering::Relaxed);
            let preferred_protocols = capabilities.get_preferred_protocols();

            // Return first protocol that should be retried
            for protocol in preferred_protocols {
                if capabilities.should_retry_protocol(protocol, &self.config) {
                    return protocol;
                }
            }
        } else {
            self.stats.cache_misses.fetch_add(1, Ordering::Relaxed);
        }

        // Default fallback: HTTP/3 -> HTTP/2 -> HTTP/1.1
        HttpVersion::Http3
    }

    /// Check if protocol should be retried for domain
    #[must_use]
    pub fn should_retry_protocol(&self, domain: &str, protocol: HttpVersion) -> bool {
        if let Some(capabilities) = self.get_domain_capabilities(domain) {
            self.stats.cache_hits.fetch_add(1, Ordering::Relaxed);
            let should_retry = capabilities.should_retry_protocol(protocol, &self.config);

            if !should_retry {
                self.stats
                    .failed_attempts_prevented
                    .fetch_add(1, Ordering::Relaxed);
            }

            should_retry
        } else {
            self.stats.cache_misses.fetch_add(1, Ordering::Relaxed);
            true // Allow attempt for unknown domains
        }
    }

    /// Update Alt-Svc endpoints for domain from response header
    ///
    /// Parses RFC 7838 Alt-Svc header and updates domain capabilities with discovered endpoints.
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - Alt-Svc header parsing fails due to invalid RFC 7838 format
    /// - `RwLock` is poisoned and cannot be acquired for endpoint updates
    /// - Endpoint validation fails during Alt-Svc header parsing
    pub fn update_alt_svc_for_domain(
        &self,
        domain: &str,
        alt_svc_header: &str,
    ) -> Result<(), String> {
        let capabilities = self.get_or_create_domain_capabilities(domain);
        capabilities.update_alt_svc_endpoints(alt_svc_header)
    }

    /// Get valid Alt-Svc endpoints for domain
    ///
    /// Returns all non-expired, validated Alt-Svc endpoints for the specified domain.
    pub fn get_alt_svc_endpoints_for_domain(&self, domain: &str) -> Vec<AltSvcEndpoint> {
        if let Some(capabilities) = self.get_domain_capabilities(domain) {
            capabilities.get_valid_alt_svc_endpoints()
        } else {
            Vec::new()
        }
    }

    /// Update Alt-Svc endpoint validation status after connection testing
    ///
    /// Updates the validation status of a specific Alt-Svc endpoint for a domain.
    /// This is called after attempting to validate an Alt-Svc endpoint to record
    /// whether the connection attempt was successful or failed.
    ///
    /// # Errors
    /// Returns `String` error if:
    /// - The specified Alt-Svc endpoint (protocol:port combination) is not found for the domain
    /// - Domain capabilities cannot be accessed due to internal state inconsistencies
    pub fn update_alt_svc_endpoint_validation_status(
        &self,
        domain: &str,
        protocol: &str,
        port: u16,
        status: AltSvcValidationStatus,
    ) -> Result<(), String> {
        let capabilities = self.get_or_create_domain_capabilities(domain);

        let mut alt_svc_map = match capabilities.alt_svc_endpoints.write() {
            Ok(guard) => guard,
            Err(poisoned) => {
                tracing::error!(
                    target: "quyc::protocols::intelligence",
                    domain = %domain,
                    "Alt-Svc endpoints mutex poisoned during status update, recovering"
                );
                poisoned.into_inner()
            }
        };

        let key = format!("{protocol}:{port}");

        if let Some(endpoint) = alt_svc_map.get_mut(&key) {
            endpoint.set_validation_status(status);

            tracing::debug!(
                target: "quyc::protocols::intelligence",
                domain = %domain,
                protocol = %protocol,
                port = port,
                status = ?status,
                "Alt-Svc endpoint validation status updated"
            );

            // Update last updated timestamp for the domain
            if let Ok(mut last_updated) = capabilities.last_updated.write() {
                *last_updated = SystemTime::now();
            }

            Ok(())
        } else {
            Err(format!(
                "Alt-Svc endpoint {protocol}:{port} not found for domain {domain}"
            ))
        }
    }

    /// Get cache statistics
    pub fn stats(&self) -> ProtocolIntelligenceStats {
        ProtocolIntelligenceStats {
            domains_tracked: std::sync::atomic::AtomicUsize::new(
                self.stats.domains_tracked.load(Ordering::Relaxed),
            ),
            cache_hits: std::sync::atomic::AtomicUsize::new(
                self.stats.cache_hits.load(Ordering::Relaxed),
            ),
            cache_misses: std::sync::atomic::AtomicUsize::new(
                self.stats.cache_misses.load(Ordering::Relaxed),
            ),
            protocol_discoveries: std::sync::atomic::AtomicUsize::new(
                self.stats.protocol_discoveries.load(Ordering::Relaxed),
            ),
            failed_attempts_prevented: std::sync::atomic::AtomicUsize::new(
                self.stats.failed_attempts_prevented.load(Ordering::Relaxed),
            ),
        }
    }

    /// Clear cache (for testing or maintenance)
    pub fn clear(&self) {
        if let Ok(mut domains) = self.domains.write() {
            domains.clear();
            self.stats.domains_tracked.store(0, Ordering::Relaxed);
        }
    }

    /// Get domain capabilities (internal)
    fn get_domain_capabilities(&self, domain: &str) -> Option<Arc<DomainCapabilities>> {
        self.domains.read().ok()?.get(domain).cloned()
    }

    /// Get or create domain capabilities (internal)
    fn get_or_create_domain_capabilities(&self, domain: &str) -> Arc<DomainCapabilities> {
        // Fast path: try to get existing capabilities
        if let Some(capabilities) = self.get_domain_capabilities(domain) {
            return capabilities;
        }

        // Slow path: create new capabilities
        let mut domains = match self.domains.write() {
            Ok(guard) => guard,
            Err(poisoned) => {
                tracing::error!(
                    target: "quyc::protocols::intelligence",
                    domain = %domain,
                    "Domain capabilities cache mutex poisoned, recovering"
                );
                poisoned.into_inner()
            }
        };

        // Double-check after acquiring write lock
        if let Some(capabilities) = domains.get(domain) {
            return capabilities.clone();
        }

        // Create new capabilities
        let capabilities = Arc::new(DomainCapabilities::new(domain.to_string()));
        domains.insert(domain.to_string(), capabilities.clone());
        self.stats.domains_tracked.fetch_add(1, Ordering::Relaxed);

        // Enforce cache size limit
        if domains.len() > self.config.max_domains {
            self.evict_oldest_domains(&mut domains);
        }

        capabilities
    }

    /// Evict oldest domains to maintain cache size limit
    fn evict_oldest_domains(&self, domains: &mut HashMap<String, Arc<DomainCapabilities>>) {
        // Remove 10% of cache when limit is exceeded
        // Use safe integer arithmetic to avoid precision loss
        let target_size = self.config.max_domains * 9 / 10; // Integer calculation: 90% of max_domains
        let to_remove = domains.len().saturating_sub(target_size);

        if to_remove == 0 {
            return;
        }

        // Collect domains with their last updated times
        let mut domain_times: Vec<(String, SystemTime)> = domains
            .iter()
            .filter_map(|(domain, capabilities)| {
                capabilities
                    .last_updated
                    .read()
                    .ok()
                    .map(|last_updated| (domain.clone(), *last_updated))
            })
            .collect();

        // Sort by last updated time (oldest first)
        domain_times.sort_by_key(|(_, time)| *time);

        // Remove oldest domains
        for (domain, _) in domain_times.into_iter().take(to_remove) {
            domains.remove(&domain);
        }
    }
}
