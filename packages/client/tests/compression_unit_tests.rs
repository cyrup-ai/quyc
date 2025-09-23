//! Compression unit tests
//!
//! These tests verify the core compression configuration features without requiring
//! the full HTTP client pipeline to compile.

use quyc_client::config::HttpConfig;

#[test]
fn test_config_defaults() {
    let config = HttpConfig::default();

    // Test that compression is enabled by default
    assert!(
        config.compression.gzip.enabled,
        "Gzip should be enabled by default"
    );
    assert!(
        config.compression.brotli.enabled,
        "Brotli should be enabled by default"
    );
    assert!(
        config.compression.deflate.enabled,
        "Deflate should be enabled by default"
    );

    // Test other default values
    assert!(
        config.pool_max_idle_per_host > 0,
        "Pool size should be positive"
    );
    assert!(config.timeout.as_secs() > 0, "Timeout should be positive");
    assert!(
        config.connect_timeout.as_secs() > 0,
        "Connect timeout should be positive"
    );
}

#[test]
fn test_compression_configuration() {
    let mut config = HttpConfig::default();

    // Test that we can modify compression settings
    config.compression.gzip.enabled = false;
    config.compression.brotli.enabled = false;
    config.compression.deflate.enabled = false;

    assert!(!config.compression.gzip.enabled, "Gzip should be disabled");
    assert!(
        !config.compression.brotli.enabled,
        "Brotli should be disabled"
    );
    assert!(
        !config.compression.deflate.enabled,
        "Deflate should be disabled"
    );

    // Test that we can set compression levels
    config.compression.gzip.level = Some(6);
    config.compression.brotli.level = Some(6);
    config.compression.deflate.level = Some(6);

    assert_eq!(
        config.compression.gzip.level,
        Some(6),
        "Gzip level should be set"
    );
    assert_eq!(
        config.compression.brotli.level,
        Some(6),
        "Brotli level should be set"
    );
    assert_eq!(
        config.compression.deflate.level,
        Some(6),
        "Deflate level should be set"
    );
}

#[test]
fn test_config_clone() {
    let config1 = HttpConfig::default();
    let config2 = config1.clone();

    // Test that cloning preserves compression settings
    assert_eq!(
        config1.compression.gzip.enabled,
        config2.compression.gzip.enabled
    );
    assert_eq!(
        config1.compression.brotli.enabled,
        config2.compression.brotli.enabled
    );
    assert_eq!(
        config1.compression.deflate.enabled,
        config2.compression.deflate.enabled
    );
}

#[test]
fn test_config_debug() {
    let config = HttpConfig::default();
    let debug_str = format!("{:?}", config);

    // Test that debug output contains compression information
    assert!(
        debug_str.contains("compression"),
        "Debug output should contain compression info"
    );
}
