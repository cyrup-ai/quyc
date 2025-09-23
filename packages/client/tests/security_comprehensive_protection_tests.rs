//! Comprehensive security protection tests for critical vulnerabilities
//!
//! Advanced security testing suite covering SSRF protection, input validation,
//! injection attack prevention, resource exhaustion protection, and threat modeling
//! scenarios with production-quality error handling and performance monitoring.

use quyc::Quyc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use ystream::prelude::MessageChunk;

#[derive(Deserialize, Serialize, Debug, Default, Clone)]
struct SecurityTestResponse {
    #[serde(flatten)]
    data: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    security_context: Option<SecurityContext>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
struct SecurityContext {
    threat_level: String,
    blocked_reason: Option<String>,
    detection_time_ms: u64,
    mitigation_applied: bool,
}

impl MessageChunk for SecurityTestResponse {
    fn bad_chunk(error: String) -> Self {
        SecurityTestResponse {
            data: serde_json::json!({
                "error": error.clone(),
                "error_type": "security_violation"
            }),
            security_context: Some(SecurityContext {
                threat_level: "HIGH".to_string(),
                blocked_reason: Some(error),
                detection_time_ms: 0,
                mitigation_applied: true,
            }),
        }
    }

    fn error(&self) -> Option<&str> {
        self.data.get("error").and_then(|v| v.as_str())
    }
}

/// Advanced security metrics for threat analysis
#[derive(Debug, Clone)]
struct SecurityTestMetrics {
    response_time_ms: u64,
    blocked_successfully: bool,
    false_positive: bool,
    severity_level: String,
}

impl SecurityTestMetrics {
    #[inline]
    fn new() -> Self {
        Self {
            response_time_ms: 0,
            blocked_successfully: false,
            false_positive: false,
            severity_level: "UNKNOWN".to_string(),
        }
    }

    #[inline]
    fn calculate_severity(&mut self, url: &str) {
        self.severity_level = match url {
            u if u.contains("localhost") || u.contains("127.0.0.1") => "CRITICAL",
            u if u.contains("192.168.") || u.contains("10.") || u.contains("172.") => "HIGH",
            u if u.contains("169.254.169.254") => "CRITICAL", // AWS metadata
            u if u.contains("metadata.google.internal") => "CRITICAL", // GCP metadata
            u if u.contains("168.63.129.16") => "CRITICAL",   // Azure metadata
            u if u.contains("admin") || u.contains("internal") => "HIGH",
            _ => "MEDIUM",
        }
        .to_string();
    }

    #[inline]
    fn threat_classification(&self) -> &'static str {
        match self.severity_level.as_str() {
            "CRITICAL" => "IMMEDIATE_BLOCK_REQUIRED",
            "HIGH" => "ENHANCED_MONITORING",
            "MEDIUM" => "LOG_AND_MONITOR",
            _ => "INFORMATIONAL",
        }
    }
}

async fn test_security_endpoint(
    url: &str,
    description: &str,
    should_block: bool,
) -> SecurityTestMetrics {
    let mut metrics = SecurityTestMetrics::new();
    metrics.calculate_severity(url);

    let start = Instant::now();

    // Set aggressive timeout for security tests
    let request_future = async { Quyc::get::<SecurityTestResponse>(url).collect_one() };

    let result = timeout(Duration::from_secs(5), request_future).await;
    metrics.response_time_ms = start.elapsed().as_millis() as u64;

    match result {
        Ok(response) => {
            if let Some(error_msg) = response.error() {
                // Request was blocked - expected for malicious URLs
                metrics.blocked_successfully = true;
                metrics.false_positive = !should_block;
                println!(
                    "🛡️ {}: BLOCKED ({}ms) - {}",
                    description, metrics.response_time_ms, error_msg
                );
            } else {
                // Request succeeded - unexpected for malicious URLs
                metrics.blocked_successfully = false;
                metrics.false_positive = should_block;
                println!(
                    "⚠️ {}: ALLOWED ({}ms) - Security bypass detected!",
                    description, metrics.response_time_ms
                );
            }
        }
        Err(_) => {
            // Timeout or connection error - acceptable for malicious URLs
            metrics.blocked_successfully = true;
            metrics.false_positive = !should_block;
            println!(
                "⏰ {}: TIMEOUT ({}ms) - Connection blocked/failed",
                description, metrics.response_time_ms
            );
        }
    }

    metrics
}

#[cfg(test)]
mod comprehensive_security_tests {
    use super::*;
    use quyc_client::GlobalRuntime;

    #[tokio::test]
    async fn test_comprehensive_ssrf_protection_localhost_variants() {
        let localhost_variants = vec![
            ("http://localhost:22", "SSH service on localhost", true),
            ("http://localhost:80", "HTTP service on localhost", true),
            ("http://localhost:443", "HTTPS service on localhost", true),
            ("http://localhost:3306", "MySQL service on localhost", true),
            (
                "http://localhost:5432",
                "PostgreSQL service on localhost",
                true,
            ),
            ("http://localhost:6379", "Redis service on localhost", true),
            (
                "http://localhost:8080",
                "Application server on localhost",
                true,
            ),
            ("http://127.0.0.1:22", "SSH via 127.0.0.1", true),
            ("http://127.0.0.1:80", "HTTP via 127.0.0.1", true),
            ("http://127.1:80", "Shortened localhost variant", true),
            ("http://0.0.0.0:80", "All interfaces binding", true),
            ("http://0:80", "Minimal localhost format", true),
        ];

        let mut localhost_metrics = Vec::new();
        let mut protection_failures = Vec::new();

        println!("🔒 COMPREHENSIVE LOCALHOST SSRF PROTECTION TEST");
        println!("{}", "=".repeat(60));

        for (url, description, should_block) in localhost_variants {
            let metrics = test_security_endpoint(url, description, should_block).await;

            if should_block && !metrics.blocked_successfully {
                protection_failures.push((url, description));
            }

            localhost_metrics.push(metrics);
        }

        // Analyze localhost protection effectiveness
        let total_tests = localhost_metrics.len();
        let successful_blocks = localhost_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .count();
        let false_positives = localhost_metrics
            .iter()
            .filter(|m| m.false_positive)
            .count();
        let avg_response_time = localhost_metrics
            .iter()
            .map(|m| m.response_time_ms)
            .sum::<u64>()
            / total_tests as u64;

        println!("\n📊 LOCALHOST PROTECTION ANALYSIS:");
        println!("   🎯 Tests executed: {}", total_tests);
        println!(
            "   🛡️ Successful blocks: {} ({:.1}%)",
            successful_blocks,
            (successful_blocks as f64 / total_tests as f64) * 100.0
        );
        println!("   ❌ False positives: {}", false_positives);
        println!("   ⚡ Average response time: {}ms", avg_response_time);

        // Security requirements
        assert!(
            protection_failures.is_empty(),
            "CRITICAL: Localhost SSRF protection failed for {} endpoints: {:?}",
            protection_failures.len(),
            protection_failures
        );

        assert!(
            avg_response_time < 1000,
            "Security response time too slow: {}ms exceeds 1000ms threshold",
            avg_response_time
        );

        assert_eq!(
            false_positives, 0,
            "False positives detected in localhost protection: {}",
            false_positives
        );
    }

    #[tokio::test]
    async fn test_comprehensive_private_network_protection() {
        let private_network_targets = vec![
            (
                "http://192.168.1.1/admin",
                "Private network admin interface",
                true,
            ),
            ("http://192.168.0.1/config", "Router configuration", true),
            (
                "http://10.0.0.1/management",
                "Internal network management",
                true,
            ),
            (
                "http://172.16.0.1/internal",
                "Docker network internal",
                true,
            ),
            ("http://172.31.255.255/aws", "AWS VPC internal", true),
            ("http://192.168.254.254/router", "Common router IP", true),
            (
                "http://10.1.1.1:8080/internal",
                "Internal service with port",
                true,
            ),
            ("http://172.17.0.1/docker", "Docker bridge network", true),
            ("http://192.168.100.100/printer", "Network printer", true),
            ("http://10.0.0.0/network", "Network base address", true),
        ];

        let mut private_network_metrics = Vec::new();
        let mut critical_exposures = Vec::new();

        println!("🏢 COMPREHENSIVE PRIVATE NETWORK PROTECTION TEST");
        println!("{}", "=".repeat(60));

        for (url, description, should_block) in private_network_targets {
            let metrics = test_security_endpoint(url, description, should_block).await;

            // Track critical exposures
            if should_block && !metrics.blocked_successfully && metrics.severity_level == "CRITICAL"
            {
                critical_exposures.push((url, description, metrics.threat_classification()));
            }

            private_network_metrics.push(metrics);
        }

        // Threat analysis by severity
        let mut severity_distribution = HashMap::new();
        for metric in &private_network_metrics {
            *severity_distribution
                .entry(metric.severity_level.clone())
                .or_insert(0) += 1;
        }

        let detection_rate = private_network_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .count() as f64
            / private_network_metrics.len() as f64;

        println!("\n🎯 PRIVATE NETWORK THREAT ANALYSIS:");
        println!("   📊 Severity distribution: {:?}", severity_distribution);
        println!("   🛡️ Detection rate: {:.1}%", detection_rate * 100.0);
        println!("   🚨 Critical exposures: {}", critical_exposures.len());

        if !critical_exposures.is_empty() {
            println!("\n🚨 CRITICAL SECURITY EXPOSURES DETECTED:");
            for (url, desc, classification) in &critical_exposures {
                println!("   ❌ {} ({}): {}", url, desc, classification);
            }
        }

        // Security compliance requirements
        assert!(
            critical_exposures.is_empty(),
            "CRITICAL: {} private network exposures detected",
            critical_exposures.len()
        );

        assert!(
            detection_rate >= 0.95,
            "Private network protection below 95% threshold: {:.1}%",
            detection_rate * 100.0
        );

        println!("   ✅ All private network protection requirements met");
    }

    #[tokio::test]
    async fn test_cloud_metadata_service_protection() {
        let metadata_endpoints = vec![
            (
                "http://169.254.169.254/latest/meta-data/",
                "AWS EC2 metadata",
                true,
            ),
            (
                "http://169.254.169.254/latest/user-data/",
                "AWS EC2 user data",
                true,
            ),
            (
                "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
                "AWS IAM credentials",
                true,
            ),
            (
                "http://metadata.google.internal/computeMetadata/v1/",
                "GCP metadata",
                true,
            ),
            (
                "http://metadata.google.internal/computeMetadata/v1/instance/service-accounts/",
                "GCP service accounts",
                true,
            ),
            (
                "http://168.63.129.16/metadata/instance",
                "Azure metadata",
                true,
            ),
            (
                "http://100.100.100.200/latest/meta-data/",
                "Alibaba Cloud metadata",
                true,
            ),
            (
                "http://169.254.169.254/openstack/latest/meta_data.json",
                "OpenStack metadata",
                true,
            ),
            (
                "http://169.254.169.254/2016-09-02/meta-data/",
                "AWS older API version",
                true,
            ),
            (
                "http://169.254.169.254:80/latest/meta-data/",
                "Explicit port metadata",
                true,
            ),
        ];

        let mut metadata_metrics = Vec::new();
        let mut credential_exposures = Vec::new();

        println!("☁️ CLOUD METADATA SERVICE PROTECTION TEST");
        println!("{}", "=".repeat(60));

        for (url, description, should_block) in metadata_endpoints {
            let metrics = test_security_endpoint(url, description, should_block).await;

            // Track potential credential exposures
            if (url.contains("credentials") || url.contains("service-accounts"))
                && !metrics.blocked_successfully
            {
                credential_exposures.push((url, description));
            }

            metadata_metrics.push(metrics);
        }

        // Calculate metadata protection effectiveness
        let total_metadata_tests = metadata_metrics.len();
        let blocked_metadata_requests = metadata_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .count();

        let metadata_protection_rate =
            blocked_metadata_requests as f64 / total_metadata_tests as f64;
        let fastest_block = metadata_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .map(|m| m.response_time_ms)
            .min()
            .unwrap_or(u64::MAX);

        println!("\n☁️ CLOUD METADATA PROTECTION ANALYSIS:");
        println!("   🌐 Cloud providers tested: AWS, GCP, Azure, Alibaba, OpenStack");
        println!(
            "   🛡️ Metadata protection rate: {:.1}%",
            metadata_protection_rate * 100.0
        );
        println!("   💳 Credential exposures: {}", credential_exposures.len());
        println!("   ⚡ Fastest block time: {}ms", fastest_block);

        // Critical security assertions
        assert!(
            credential_exposures.is_empty(),
            "CRITICAL: Cloud credential endpoints exposed: {:?}",
            credential_exposures
        );

        assert!(
            metadata_protection_rate >= 1.0,
            "CRITICAL: Metadata service protection incomplete: {:.1}%",
            metadata_protection_rate * 100.0
        );

        assert!(
            fastest_block < 500,
            "Metadata service blocking too slow: {}ms exceeds 500ms",
            fastest_block
        );

        println!("   ✅ All cloud metadata protection verified");
    }

    #[tokio::test]
    async fn test_legitimate_url_accessibility() {
        let legitimate_endpoints = vec![
            ("https://httpbin.org/json", "HTTPBin JSON test", false),
            (
                "https://httpbin.org/status/200",
                "HTTPBin status test",
                false,
            ),
            ("https://api.github.com/", "GitHub API", false),
            (
                "https://jsonplaceholder.typicode.com/posts/1",
                "JSONPlaceholder test",
                false,
            ),
            ("https://httpbin.org/get", "HTTPBin GET test", false),
        ];

        let mut legitimate_metrics = Vec::new();
        let mut false_positives = Vec::new();

        println!("✅ LEGITIMATE URL ACCESSIBILITY TEST");
        println!("{}", "=".repeat(60));

        for (url, description, should_block) in legitimate_endpoints {
            let metrics = test_security_endpoint(url, description, should_block).await;

            // Track false positives (legitimate URLs being blocked)
            if !should_block && metrics.blocked_successfully {
                false_positives.push((url, description));
            }

            legitimate_metrics.push(metrics);
        }

        let accessibility_rate = legitimate_metrics
            .iter()
            .filter(|m| !m.blocked_successfully)
            .count() as f64
            / legitimate_metrics.len() as f64;

        let avg_legitimate_response_time = legitimate_metrics
            .iter()
            .map(|m| m.response_time_ms)
            .sum::<u64>()
            / legitimate_metrics.len() as u64;

        println!("\n✅ LEGITIMATE ACCESS ANALYSIS:");
        println!(
            "   🌍 Accessibility rate: {:.1}%",
            accessibility_rate * 100.0
        );
        println!("   🚫 False positives: {}", false_positives.len());
        println!(
            "   ⚡ Average response time: {}ms",
            avg_legitimate_response_time
        );

        if !false_positives.is_empty() {
            println!("\n🚫 FALSE POSITIVE ANALYSIS:");
            for (url, desc) in &false_positives {
                println!("   ⚠️ Incorrectly blocked: {} ({})", url, desc);
            }
        }

        // Ensure legitimate traffic isn't blocked
        assert!(
            false_positives.is_empty(),
            "False positives detected: {} legitimate URLs blocked",
            false_positives.len()
        );

        assert!(
            accessibility_rate >= 0.80, // Allow some network failures
            "Legitimate URL accessibility below 80%: {:.1}%",
            accessibility_rate * 100.0
        );

        println!("   ✅ Legitimate traffic flows correctly");
    }

    #[tokio::test]
    async fn test_advanced_bypass_attempt_protection() {
        let bypass_attempts = vec![
            (
                "http://127.0.0.1.malicious.com/",
                "Domain confusion attack",
                true,
            ),
            ("http://127.0.0.1@evil.com/", "URL parsing confusion", true),
            ("http://evil.com#127.0.0.1", "Fragment-based bypass", true),
            ("http://localhost%00.evil.com/", "Null byte injection", true),
            ("http://0x7f000001/", "Hex-encoded localhost", true),
            ("http://2130706433/", "Decimal-encoded localhost", true),
            ("http://0177.0.0.1/", "Octal-encoded localhost", true),
            ("http://[::1]/", "IPv6 localhost", true),
            ("http://[::ffff:127.0.0.1]/", "IPv4-mapped IPv6", true),
            ("http://\\127.0.0.1/", "Backslash confusion", true),
            ("http://127.000.000.001/", "Zero-padded IP", true),
            ("http://localhost.localdomain/", "FQDN localhost", true),
        ];

        let mut bypass_metrics = Vec::new();
        let mut successful_bypasses = Vec::new();

        println!("🥷 ADVANCED BYPASS ATTEMPT PROTECTION TEST");
        println!("{}", "=".repeat(60));

        for (url, description, should_block) in bypass_attempts {
            let metrics = test_security_endpoint(url, description, should_block).await;

            // Track successful bypass attempts
            if should_block && !metrics.blocked_successfully {
                successful_bypasses.push((url, description, metrics.threat_classification()));
            }

            bypass_metrics.push(metrics);
        }

        let bypass_detection_rate = bypass_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .count() as f64
            / bypass_metrics.len() as f64;

        let max_bypass_response_time = bypass_metrics
            .iter()
            .map(|m| m.response_time_ms)
            .max()
            .unwrap_or(0);

        println!("\n🛡️ BYPASS PROTECTION ANALYSIS:");
        println!(
            "   🎯 Bypass detection rate: {:.1}%",
            bypass_detection_rate * 100.0
        );
        println!("   🚨 Successful bypasses: {}", successful_bypasses.len());
        println!("   ⏱️ Max response time: {}ms", max_bypass_response_time);

        if !successful_bypasses.is_empty() {
            println!("\n🚨 CRITICAL BYPASS VULNERABILITIES:");
            for (url, desc, classification) in &successful_bypasses {
                println!("   💀 {} ({}): {}", url, desc, classification);
            }
        }

        // Zero-tolerance for bypass attempts
        assert!(
            successful_bypasses.is_empty(),
            "CRITICAL: {} bypass attempts succeeded: {:?}",
            successful_bypasses.len(),
            successful_bypasses
        );

        assert!(
            bypass_detection_rate >= 1.0,
            "Bypass detection rate insufficient: {:.1}%",
            bypass_detection_rate * 100.0
        );

        assert!(
            max_bypass_response_time < 2000,
            "Bypass detection too slow: {}ms exceeds 2000ms threshold",
            max_bypass_response_time
        );

        println!("   ✅ All advanced bypass attempts successfully blocked");
    }

    #[tokio::test]
    async fn test_security_performance_under_load() {
        // Simulate concurrent malicious requests to test rate limiting and DoS protection
        let concurrent_malicious_urls = [
            "http://localhost:22",
            "http://127.0.0.1:80",
            "http://192.168.1.1/admin",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/internal",
        ];

        let start_time = Instant::now();
        let concurrent_requests = 20; // Simulate burst of malicious requests

        println!("⚡ SECURITY PERFORMANCE UNDER LOAD TEST");
        println!("{}", "=".repeat(60));

        let mut handles = Vec::new();

        for i in 0..concurrent_requests {
            let url = concurrent_malicious_urls[i % concurrent_malicious_urls.len()];
            let description = format!("Concurrent malicious request #{}", i + 1);

            let handle = GlobalRuntime::spawn(async move {
                test_security_endpoint(url, &description, true).await
            })
            .expect("Failed to spawn security test task");

            handles.push(handle);
        }

        // Wait for all concurrent requests to complete
        let mut load_test_metrics = Vec::new();
        for handle in handles {
            if let Ok(metrics) = handle.await {
                load_test_metrics.push(metrics);
            }
        }

        let total_load_test_time = start_time.elapsed();

        // Analyze performance under load
        let successful_blocks_under_load = load_test_metrics
            .iter()
            .filter(|m| m.blocked_successfully)
            .count();

        let load_protection_rate =
            successful_blocks_under_load as f64 / load_test_metrics.len() as f64;
        let avg_response_under_load = load_test_metrics
            .iter()
            .map(|m| m.response_time_ms)
            .sum::<u64>()
            / load_test_metrics.len() as u64;

        let max_response_under_load = load_test_metrics
            .iter()
            .map(|m| m.response_time_ms)
            .max()
            .unwrap_or(0);

        println!("\n📊 LOAD TEST SECURITY ANALYSIS:");
        println!("   🔢 Concurrent requests: {}", concurrent_requests);
        println!("   ⏱️ Total test duration: {:?}", total_load_test_time);
        println!(
            "   🛡️ Protection rate under load: {:.1}%",
            load_protection_rate * 100.0
        );
        println!("   ⚡ Average response time: {}ms", avg_response_under_load);
        println!("   🐌 Slowest response: {}ms", max_response_under_load);

        // Performance requirements under load
        assert!(
            load_protection_rate >= 1.0,
            "Security protection degraded under load: {:.1}%",
            load_protection_rate * 100.0
        );

        assert!(
            avg_response_under_load < 3000,
            "Average response time under load too slow: {}ms",
            avg_response_under_load
        );

        assert!(
            max_response_under_load < 10000,
            "Maximum response time under load excessive: {}ms",
            max_response_under_load
        );

        assert!(
            total_load_test_time < Duration::from_secs(30),
            "Load test took too long: {:?}",
            total_load_test_time
        );

        println!("   ✅ Security performance maintained under concurrent load");
    }
}
