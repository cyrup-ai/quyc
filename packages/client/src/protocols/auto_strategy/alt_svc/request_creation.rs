//! Alt-Svc request creation and validation
//!
//! Creates modified requests for Alt-Svc endpoints with proper configuration copying.

use crate::protocols::intelligence::AltSvcEndpoint;
use crate::http::HttpRequest;

/// Alt-Svc request creation operations
pub struct RequestCreator;

impl RequestCreator {
    /// Create new Alt-Svc request creator
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Create and validate Alt-Svc request with error handling
    pub fn create_validated_alt_svc_request(&self, endpoint: &AltSvcEndpoint, original_request: &HttpRequest) -> Option<HttpRequest> {
        match Self::create_alt_svc_request(endpoint, original_request) {
            Ok(request) => Some(request),
            Err(e) => {
                tracing::warn!(
                    target: "quyc::protocols::auto",
                    protocol = %endpoint.protocol,
                    port = endpoint.port,
                    host = ?endpoint.host,
                    error = %e,
                    "Failed to create Alt-Svc request"
                );
                None
            }
        }
    }
    
    /// Create modified request for Alt-Svc endpoint
    /// 
    /// Constructs a new `HttpRequest` with the Alt-Svc endpoint's host and port,
    /// copying all properties from the original request.
    ///
    /// # Errors
    ///
    /// Returns `String` error if:
    /// - Original request URL cannot be parsed
    /// - Alt-Svc host cannot be set on the URL
    /// - Alt-Svc port is invalid
    fn create_alt_svc_request(endpoint: &AltSvcEndpoint, original_request: &HttpRequest) -> Result<HttpRequest, String> {
        use crate::http::url::parse_url;
        
        // Parse original URL
        let mut url = parse_url(original_request.url().as_str())
            .map_err(|_| "Failed to parse original request URL")?;
        
        // Set Alt-Svc host if specified (None means same host as original)
        if let Some(ref alt_host) = endpoint.host {
            url.set_host(Some(alt_host))
                .map_err(|_| "Failed to set Alt-Svc host")?;
        }
        
        // Set Alt-Svc port
        url.set_port(Some(endpoint.port))
            .map_err(|()| "Failed to set Alt-Svc port")?;
        
        // Create new request using proper constructor with all original properties
        let mut request = HttpRequest::new(
            original_request.method().clone(),
            url,
            Some(original_request.headers().clone()),
            original_request.body().cloned(),
            original_request.timeout(),
        );
        
        // Copy all configuration properties from original request
        request.cors = original_request.cors;
        request.follow_redirects = original_request.follow_redirects;
        request.max_redirects = original_request.max_redirects;
        request.compress = original_request.compress;
        
        // Copy authentication
        request.auth.clone_from(&original_request.auth);
        
        // Copy cache settings
        request.cache_control.clone_from(&original_request.cache_control);
        request.etag.clone_from(&original_request.etag);
        
        // Copy metadata
        request.user_agent.clone_from(&original_request.user_agent);
        request.referer.clone_from(&original_request.referer);
        
        // Copy protocol-specific options
        request.h2_prior_knowledge = original_request.h2_prior_knowledge;
        request.h3_alt_svc = original_request.h3_alt_svc;
        
        // Copy retry configuration if available (using getter method)
        if let Some(retry_attempts) = original_request.retry_attempts() {
            request = request.with_retry_attempts(retry_attempts);
        }
        
        // Copy version
        request = request.with_version(original_request.version());
        
        // Copy stream ID if present
        if let Some(stream_id) = original_request.stream_id {
            request = request.with_stream_id(stream_id);
        }
        
        Ok(request)
    }
}

impl Default for RequestCreator {
    fn default() -> Self {
        Self::new()
    }
}