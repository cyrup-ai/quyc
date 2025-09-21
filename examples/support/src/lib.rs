//! Shared utilities for Quyc examples
//!
//! This crate provides common initialization, logging, and helper functions
//! used across all focused examples.

use std::sync::Once;

static INIT: Once = Once::new();

/// Initialize logging and crypto provider for examples
pub fn init_example() {
    INIT.call_once(|| {
        // Initialize rustls crypto provider
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        
        // Initialize env_logger for http3's native debug logging
        unsafe {
            std::env::set_var("RUST_LOG", "http3=debug,hyper=debug,quyc=debug");
        }
        env_logger::init();
        println!("✨ Enabled http3's native HTTP debug logging");
    });
}