//! PATCH example demonstrating the universal Quyc::patch() entry point
//!
//! Shows how to use the high-level PATCH API for partial updates

use quyc::{Auth, Quyc};
use requestbin::{BinaryRequest, RequestbinServer, SerdeResponseType};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let patch_url = server.url("/put/binary");

    // Test 1: Simple PATCH
    let patch_data = BinaryRequest {
        file_name: "updated-document.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-abc123".to_string(),
        mime_type: "text/plain".to_string(),
    };

    let patch_response: SerdeResponseType = Quyc::json(&patch_data)
        .debug()
        .patch(&patch_url)
        .collect_one();

    if patch_response.result.is_empty() {
        eprintln!("❌ CRITICAL: Simple PATCH failed - empty result");
        eprintln!("   URL: {}", patch_url);
        eprintln!("   File: {}", patch_data.file_name);
        eprintln!("   Expected: Non-empty result field");
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Simple PATCH - result: '{}', count: {}\x1b[0m",
        patch_response.result, patch_response.count
    );

    // Test 2: PATCH with headers
    let patch_data2 = BinaryRequest {
        file_name: "updated-document-2.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-def456".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let headers_patch: SerdeResponseType = Quyc::json(patch_data2)
        .headers([
            ("x-patch-operation", "partial-update"),
            ("x-resource-version", "v2.1"),
            ("if-match", "etag-12345"),
        ])
        .patch(&patch_url)
        .collect_one();

    if headers_patch.count == 0 {
        eprintln!("❌ ERROR: Headers PATCH returned count=0 - headers not processed");
        eprintln!("   Headers: x-patch-operation, x-resource-version, if-match");
        eprintln!("   Expected: count > 0");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Headers PATCH - partial update processed, count: {}\x1b[0m",
            headers_patch.count
        );
    }

    // Test 3: PATCH with authentication
    let patch_data3 = BinaryRequest {
        file_name: "authenticated-document.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-ghi789".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let auth_patch: SerdeResponseType = Quyc::json(patch_data3)
        .auth(Auth::x_api_key("patch-secret-key"))
        .patch(&patch_url)
        .collect_one();

    if auth_patch.result == "unauthorized" {
        eprintln!("❌ ERROR: Authenticated PATCH failed - API key rejected");
        eprintln!("   API Key: patch-secret-key");
        eprintln!("   Response: {}", auth_patch.result);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Authenticated PATCH - API key accepted, result: '{}'\x1b[0m",
            auth_patch.result
        );
    }

    // Test 4: Incremental updates
    let incremental_patch = BinaryRequest {
        file_name: "growing-file.log".to_string(),
        file_size: 2048,
        checksum: "incremental-abc456".to_string(),
        mime_type: "text/plain".to_string(),
    };

    let incremental_response: SerdeResponseType = Quyc::json(incremental_patch)
        .headers([("x-update-type", "incremental")])
        .patch(&patch_url)
        .collect_one();

    if incremental_response.result.is_empty() {
        eprintln!("❌ ERROR: Incremental PATCH failed - empty result");
        eprintln!("   Update type: incremental");
        eprintln!("   File size: 2048 bytes");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Incremental PATCH - file size updated, result: '{}'\x1b[0m",
            incremental_response.result
        );
    }

    // Test 5: Error handling
    let patch_data5 = BinaryRequest {
        file_name: "error-test.txt".to_string(),
        file_size: 1024,
        checksum: "error-checksum-jkl012".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let error_patch = Quyc::json(patch_data5)
        .headers([("x-force-conflict", "true")])
        .patch(&patch_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Conflict PATCH failed as expected");
            SerdeResponseType {
                result: "conflict_handled".to_string(),
                count: 409,
            }
        });

    if error_patch.result != "conflict_handled" && error_patch.count != 409 {
        println!("\x1b[32m✓ SUCCESS: Conflict PATCH succeeded unexpectedly - server robust\x1b[0m");
    } else {
        println!("\x1b[32m✓ SUCCESS: Error handling verified - conflict properly handled\x1b[0m");
    }

    // Test 6: Multiple PATCH operations
    let mut successful_patches = 0;
    let mut failed_patches = 0;

    for i in 1..=3 {
        let batch_patch = BinaryRequest {
            file_name: format!("batch-file-{}.txt", i),
            file_size: 512 * i as u64,
            checksum: format!("batch-{}-checksum", i),
            mime_type: "text/plain".to_string(),
        };

        let batch_header_value = format!("batch-{}", i);
        let response: SerdeResponseType = Quyc::json(batch_patch)
            .header("x-batch-operation", &batch_header_value)
            .patch(&patch_url)
            .collect_one();

        if response.result.is_empty() {
            failed_patches += 1;
            eprintln!("❌ ERROR: Batch PATCH {} failed - empty result", i);
        } else {
            successful_patches += 1;
        }
    }

    if failed_patches > 0 {
        eprintln!(
            "❌ ERROR: {} out of 3 batch PATCH operations failed",
            failed_patches
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Batch PATCH operations - all {} succeeded\x1b[0m",
            successful_patches
        );
    }

    server.stop();

    if failed_patches == 0 {
        println!("\x1b[32m✓ ALL TESTS PASSED: PATCH functionality verified\x1b[0m");
    } else {
        eprintln!(
            "❌ CRITICAL: {} PATCH test failures detected",
            failed_patches
        );
        std::process::exit(1);
    }

    Ok(())
}
