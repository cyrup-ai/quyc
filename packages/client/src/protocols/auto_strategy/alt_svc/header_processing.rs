//! Alt-Svc header extraction and processing
//!
//! Handles RFC 7838 Alt-Svc header parsing and domain intelligence updates.

use std::sync::Arc;

use crate::http::HttpResponse;
use crate::protocols::intelligence::ProtocolIntelligence;

/// Alt-Svc header processing operations
pub struct HeaderProcessor {
    /// Protocol intelligence for Alt-Svc management
    intelligence: Arc<ProtocolIntelligence>,
}

impl HeaderProcessor {
    /// Create new Alt-Svc header processor
    #[must_use]
    pub fn new(intelligence: Arc<ProtocolIntelligence>) -> Self {
        Self { intelligence }
    }

    /// Extract Alt-Svc header from successful response and update domain intelligence
    ///
    /// Implements RFC 7838 Alt-Svc header processing for service discovery.
    pub fn extract_and_process_alt_svc(&self, domain: &str, response: &HttpResponse) {
        // Extract Alt-Svc header from response
        if let Some(alt_svc_header) = response.header("alt-svc") {
            // Convert http::HeaderValue to string safely
            match alt_svc_header.to_str() {
                Ok(alt_svc_str) if !alt_svc_str.is_empty() => {
                    match self
                        .intelligence
                        .update_alt_svc_for_domain(domain, alt_svc_str)
                    {
                        Ok(()) => {
                            tracing::debug!(
                                target: "quyc::protocols::auto",
                                domain = %domain,
                                alt_svc_header = %alt_svc_str,
                                "Successfully processed Alt-Svc header"
                            );
                        }
                        Err(e) => {
                            tracing::warn!(
                                target: "quyc::protocols::auto",
                                domain = %domain,
                                alt_svc_header = %alt_svc_str,
                                error = %e,
                                "Failed to process Alt-Svc header"
                            );
                        }
                    }
                }
                Ok(_) => {
                    // Empty Alt-Svc header, ignore
                }
                Err(_) => {
                    tracing::warn!(
                        target: "quyc::protocols::auto",
                        domain = %domain,
                        "Alt-Svc header contains invalid UTF-8, ignoring"
                    );
                }
            }
        }
    }
}
