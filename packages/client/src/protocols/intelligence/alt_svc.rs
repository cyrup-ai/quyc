//! Alt-Svc endpoint parsing and management
//!
//! This module provides RFC 7838 compliant Alt-Svc header parsing and
//! endpoint validation functionality for protocol intelligence.

use std::time::{Duration, SystemTime};

use super::types::{AltSvcEndpoint, AltSvcValidationStatus, DomainCapabilities};

impl DomainCapabilities {
    /// Validate Alt-Svc endpoint format and feasibility (does not perform connection testing)
    #[must_use]
    pub fn validate_alt_svc_endpoint(&self, endpoint: &mut AltSvcEndpoint) -> bool {
        // Check if endpoint has expired
        if endpoint.is_expired() {
            endpoint.set_validation_status(AltSvcValidationStatus::Expired);
            tracing::debug!(
                target: "quyc::protocols::intelligence",
                domain = %self.domain,
                protocol = %endpoint.protocol,
                port = endpoint.port,
                "Alt-Svc endpoint expired"
            );
            return false;
        }
        
        // Validate protocol support
        if !matches!(endpoint.protocol.as_str(), "h3" | "h2" | "h1") {
            endpoint.set_validation_status(AltSvcValidationStatus::Invalid);
            tracing::warn!(
                target: "quyc::protocols::intelligence",
                domain = %self.domain,
                protocol = %endpoint.protocol,
                port = endpoint.port,
                "Unsupported Alt-Svc protocol"
            );
            return false;
        }
        
        // Validate port range
        if endpoint.port == 0 {
            endpoint.set_validation_status(AltSvcValidationStatus::Invalid);
            tracing::warn!(
                target: "quyc::protocols::intelligence",
                domain = %self.domain,
                protocol = %endpoint.protocol,
                port = endpoint.port,
                "Invalid Alt-Svc port: zero not allowed"
            );
            return false;
        }
        
        // Validate that test URL can be constructed
        match self.build_alt_svc_test_url(endpoint) {
            Ok(_) => {
                // Format validation successful - mark as unknown pending connection test
                endpoint.set_validation_status(AltSvcValidationStatus::Unknown);
                
                tracing::debug!(
                    target: "quyc::protocols::intelligence",
                    domain = %self.domain,
                    protocol = %endpoint.protocol,
                    port = endpoint.port,
                    "Alt-Svc endpoint format validation successful"
                );
                
                true
            },
            Err(e) => {
                endpoint.set_validation_status(AltSvcValidationStatus::Invalid);
                tracing::error!(
                    target: "quyc::protocols::intelligence",
                    domain = %self.domain,
                    protocol = %endpoint.protocol,
                    port = endpoint.port,
                    error = %e,
                    "Failed to build test URL for Alt-Svc endpoint"
                );
                false
            }
        }
    }
    
    /// Parse RFC 7838 Alt-Svc header value
    /// 
    /// # Errors
    /// 
    /// Returns `String` error if header format is invalid, protocol is unsupported,
    /// port parsing fails, or endpoint construction fails.
    pub fn parse_alt_svc_header(header_value: &str) -> Result<Vec<AltSvcEndpoint>, String> {
        let mut endpoints = Vec::new();
        
        // Handle "clear" directive
        if header_value.trim().eq_ignore_ascii_case("clear") {
            return Ok(endpoints); // Return empty list to clear endpoints
        }
        
        // Split by comma to handle multiple Alt-Svc entries
        for entry in header_value.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            
            // Parse entry format: protocol="host:port"; ma=max_age; other=params
            let parts: Vec<&str> = entry.splitn(2, ';').collect();
            if parts.is_empty() {
                continue;
            }
            
            let protocol_part = parts[0].trim();
            
            // Extract protocol and endpoint
            let (protocol, host, port) = Self::parse_protocol_endpoint(protocol_part)?;
            
            // Parse parameters (ma=max_age, etc.)
            let mut max_age = Duration::from_secs(86400); // Default 24 hours
            
            if parts.len() > 1 {
                for param in parts[1].split(';') {
                    let param = param.trim();
                    if let Some(stripped) = param.strip_prefix("ma=")
                        && let Ok(seconds) = stripped.parse::<u64>() {
                        max_age = Duration::from_secs(seconds);
                    }
                }
            }
            
            endpoints.push(AltSvcEndpoint {
                protocol,
                host,
                port,
                max_age,
                discovered_at: SystemTime::now(),
                last_validated: None,
                validation_status: AltSvcValidationStatus::Unknown,
            });
        }
        
        Ok(endpoints)
    }
    
    /// Parse protocol and endpoint from Alt-Svc entry
    fn parse_protocol_endpoint(protocol_part: &str) -> Result<(String, Option<String>, u16), String> {
        let eq_pos = protocol_part.find('=')
            .ok_or("Invalid Alt-Svc format: missing '=' separator")?;
        
        let protocol = protocol_part[..eq_pos].trim().to_string();
        let endpoint = protocol_part[eq_pos + 1..].trim();
        
        // Remove quotes if present
        let endpoint = if endpoint.starts_with('"') && endpoint.ends_with('"') {
            &endpoint[1..endpoint.len() - 1]
        } else {
            endpoint
        };
        
        // Parse endpoint - can be ":port" or "host:port"
        if let Some(port_str) = endpoint.strip_prefix(':') {
            // Same host, different port
            let port = port_str.parse::<u16>()
                .map_err(|_| format!("Invalid port in Alt-Svc: {port_str}"))?;
            Ok((protocol, None, port))
        } else {
            // Different host and port
            let colon_pos = endpoint.rfind(':')
                .ok_or("Invalid Alt-Svc endpoint: missing port")?;
            
            let host = endpoint[..colon_pos].trim().to_string();
            let port_str = &endpoint[colon_pos + 1..];
            let port = port_str.parse::<u16>()
                .map_err(|_| format!("Invalid port in Alt-Svc: {port_str}"))?;
            
            Ok((protocol, Some(host), port))
        }
    }
    
    /// Build test URL for Alt-Svc endpoint validation
    fn build_alt_svc_test_url(&self, endpoint: &AltSvcEndpoint) -> Result<String, String> {
        // Create base URL for this domain
        let base_url = format!("https://{}", self.domain);
        let parsed_url = url::Url::parse(&base_url)
            .map_err(|_| "Failed to parse base URL for Alt-Svc test")?;
        
        let mut url = parsed_url;
        
        // Set alternative host if specified
        if let Some(ref alt_host) = endpoint.host {
            url.set_host(Some(alt_host))
                .map_err(|_| "Failed to set alternative host for Alt-Svc test")?;
        }
        
        // Set alternative port
        url.set_port(Some(endpoint.port))
            .map_err(|()| "Failed to set alternative port for Alt-Svc test")?;
        
        Ok(url.to_string())
    }
}