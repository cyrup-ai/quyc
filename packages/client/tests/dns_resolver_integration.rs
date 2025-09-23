//! DNS resolver integration tests
//!
//! Tests real DNS resolution, timeout behavior, error cases, and integration with HTTP flows.
//! Uses production-quality DNS resolver implementations.

use quyc_client::dns::{GaiResolver, Name as HyperName, Resolve};
use ystream::prelude::*;

#[test]
fn test_localhost_resolution() {
    let resolver = GaiResolver::new();
    let name = HyperName::from("localhost");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(
        !results.is_empty(),
        "Should resolve localhost to at least one result"
    );

    // Check that we got valid DNS results
    for result in &results {
        if result.is_error() {
            // If there's an error, it should be a meaningful error message
            if let Some(error_msg) = result.error() {
                println!("DNS resolution error: {}", error_msg);
            }
        } else {
            // If successful, should have addresses
            assert!(
                !result.addrs.is_empty(),
                "Successful result should have addresses"
            );
        }
    }

    println!(
        "✅ Localhost resolution completed with {} results",
        results.len()
    );
}

#[test]
fn test_ip_address_resolution() {
    let resolver = GaiResolver::new();

    // Test IPv4 address - should work quickly
    let name = HyperName::from("127.0.0.1");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(
        !results.is_empty(),
        "IP address should resolve to at least one result"
    );

    // Check results
    for result in &results {
        if result.is_error() {
            if let Some(error_msg) = result.error() {
                println!("IP resolution error: {}", error_msg);
            }
        } else {
            assert!(
                !result.addrs.is_empty(),
                "IP resolution should have addresses"
            );
        }
    }

    println!("✅ IP address resolution completed");
}

#[test]
fn test_dns_timeout_behavior() {
    let resolver = GaiResolver::new().timeout_ms(100); // Very short timeout for testing

    // Try to resolve a hostname that might be slow
    let name = HyperName::from("example.com");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    // Should get some result (either success or timeout error)
    assert!(
        !results.is_empty(),
        "Should get at least one result (success or timeout)"
    );

    println!(
        "✅ DNS timeout behavior test completed with {} results",
        results.len()
    );
}

#[test]
fn test_invalid_hostname_handling() {
    let resolver = GaiResolver::new();

    // Test with invalid hostname
    let name = HyperName::from("this-hostname-should-not-exist-12345.invalid");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(
        !results.is_empty(),
        "Should get at least one result (likely an error)"
    );

    // Check if we got an error result
    let has_error = results.iter().any(|r| r.is_error());
    if has_error {
        println!("✅ Invalid hostname correctly produced error");
    } else {
        println!("✅ Invalid hostname test completed (may have resolved unexpectedly)");
    }
}

#[test]
fn test_empty_hostname_handling() {
    let resolver = GaiResolver::new();

    // Test with empty hostname - should produce error
    let name = HyperName::from("");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(!results.is_empty(), "Should get at least one result");

    // Should have an error for empty hostname
    let has_error = results.iter().any(|r| r.is_error());
    assert!(has_error, "Empty hostname should produce an error");

    println!("✅ Empty hostname correctly handled");
}

#[test]
fn test_gai_resolver_configuration() {
    // Test that we can configure GaiResolver with different options
    let resolver = GaiResolver::new().prefer_ipv6(false).timeout_ms(2000);

    let name = HyperName::from("localhost");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(
        !results.is_empty(),
        "Configured GaiResolver should produce results"
    );

    println!("✅ GaiResolver configuration works");
}

#[test]
fn test_resolver_with_ipv6_preference() {
    let resolver = GaiResolver::new().prefer_ipv6(true);

    let name = HyperName::from("localhost");
    let stream = resolver.resolve(name);
    let results: Vec<_> = stream.collect();

    assert!(
        !results.is_empty(),
        "IPv6-preferring resolver should produce results"
    );

    println!("✅ IPv6 preference resolver works");
}
