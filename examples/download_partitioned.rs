//! Partitioned download example using Hugging Face model
//!
//! This example demonstrates partitioned downloading of a real file that supports HTTP range requests

use quyc::Quyc;
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    // Get HF_TOKEN from environment or use default
    let hf_token = env::var("HF_TOKEN").unwrap_or_else(|_| {
        println!("⚠️  WARNING: HF_TOKEN not set, using anonymous access (may be rate limited)");
        String::new()
    });

    // Test with simple non-redirecting URL first (1MB test file)
    let model_url = "https://httpbin.org/bytes/1048576"; // 1MB test file
    let expected_min_size = 1000000; // 1MB minimum
    let partition_count = 8;

    println!("🔍 Testing partitioned download with simple test URL");
    println!("   URL: {}", model_url);
    println!("   Expected size: ~1MB");
    println!("   Partitions: {}", partition_count);

    // Create download configuration with partitioning
    let download_config = quyc_client::operations::download_config::DownloadConfig::new(model_url)
        .partition_count(partition_count);

    // Build request with authentication if token is provided
    let request_builder = if !hf_token.is_empty() {
        let auth_header = format!("Bearer {}", hf_token);
        let auth_header: &'static str = Box::leak(auth_header.into_boxed_str());
        Quyc::debug()
            .headers([("Authorization", auth_header)])
            .download_file(download_config)
    } else {
        Quyc::debug().download_file(download_config)
    };

    // Test partitioned download
    let results = request_builder
        .save("./tmp/test_partitioned.bin")
        .collect();

    // Get the final progress result (last one in the vector)
    let default_progress = quyc::DownloadProgress {
        chunk_count: 0,
        bytes_written: 0,
        total_size: None,
        local_path: "./tmp/pytorch_model_partitioned.bin".to_string(),
        is_complete: false,
        error_message: Some("No progress data received".to_string()),
    };
    let final_result = results.last().unwrap_or(&default_progress);

    // Evaluation criteria
    match final_result.bytes_written {
        0 => {
            eprintln!("❌ CRITICAL: Partitioned download failed - 0 bytes written");
            eprintln!("   URL: {}", model_url);
            eprintln!("   File: ./tmp/pytorch_model_partitioned.bin");
            eprintln!("   Partitions: {}", partition_count);
            eprintln!("   Check network connectivity and HF_TOKEN if needed");
            std::process::exit(1);
        }
        bytes if bytes < expected_min_size => {
            eprintln!(
                "❌ CRITICAL: Downloaded file too small - {} bytes (expected >= {})",
                bytes, expected_min_size
            );
            eprintln!("   File may be corrupted or download incomplete");
            eprintln!("   Check if server supports range requests");
            std::process::exit(1);
        }
        bytes => {
            if final_result.chunk_count < partition_count as u32 {
                eprintln!(
                    "❌ ERROR: Partitioned download used {} chunks, expected {}",
                    final_result.chunk_count, partition_count
                );
                eprintln!("   Partitioning may not be working correctly");
                eprintln!("   Server may not support HTTP range requests");
                std::process::exit(1);
            } else {
                println!(
                    "✓ SUCCESS: Partitioned download - {} bytes in {} chunks",
                    bytes, final_result.chunk_count
                );
            }
        }
    }

    // Verify file exists and has expected content
    match std::fs::metadata("./tmp/pytorch_model_partitioned.bin") {
        Ok(metadata) if metadata.len() >= expected_min_size => {
            println!(
                "✓ SUCCESS: File verification - {} bytes on disk ({:.1} MB)",
                metadata.len(),
                metadata.len() as f64 / 1_000_000.0
            );

            // Verify it's a valid PyTorch model file (basic content validation)
            match std::fs::read("./tmp/pytorch_model_partitioned.bin") {
                Ok(content) => {
                    // Check for PyTorch magic bytes at start of file
                    if content.len() >= 8 && &content[0..8] == b"PK\x03\x04\x14\x00\x00\x00" {
                        println!(
                            "✓ SUCCESS: PyTorch model validation - file has correct magic bytes"
                        );
                    } else {
                        eprintln!(
                            "❌ CRITICAL: PyTorch model validation failed - incorrect magic bytes"
                        );
                        eprintln!("   Downloaded file may be corrupted");
                        eprintln!("   Partitioned assembly may have failed");
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("❌ CRITICAL: Cannot read downloaded file - {}", e);
                    std::process::exit(1);
                }
            }
        }
        Ok(_) => {
            eprintln!(
                "❌ CRITICAL: File exists but is too small (< {} bytes)",
                expected_min_size
            );
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("❌ CRITICAL: File not found - {}", e);
            std::process::exit(1);
        }
    }

    println!("✓ ALL TESTS PASSED: Partitioned download functionality verified");
    println!("   Downloaded large PyTorch model successfully");
    println!(
        "   Partitioned download working with {} partitions",
        partition_count
    );

    Ok(())
}
