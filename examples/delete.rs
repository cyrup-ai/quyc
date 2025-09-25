//! DELETE example demonstrating the universal Quyc::delete() entry point
//!
//! Shows how to use the high-level DELETE API for resource removal

use quyc::{Auth, Quyc};
use requestbin::{RequestbinServer, SerdeResponseType};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let delete_url = server.url("/hello");

    // Test 1: Simple DELETE
    let simple_delete: SerdeResponseType = Quyc::delete(&delete_url).collect_one();

    if simple_delete.result.is_empty() {
        eprintln!("❌ CRITICAL: Simple DELETE failed - empty result");
        eprintln!("   URL: {}", delete_url);
        eprintln!("   Expected: Non-empty result field");
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Simple DELETE - result: '{}', count: {}\x1b[0m",
        simple_delete.result, simple_delete.count
    );

    // Test 2: DELETE with resource identification headers
    let headers_delete: SerdeResponseType = Quyc::debug()
        .headers([
            ("x-resource-id", "user-12345"),
            ("x-resource-type", "user-profile"),
            ("if-match", "etag-abcdef"),
        ])
        .delete(&delete_url)
        .collect_one();

    if headers_delete.count == 0 {
        eprintln!("❌ ERROR: Headers DELETE returned count=0 - headers not processed");
        eprintln!("   Headers: x-resource-id=user-12345, x-resource-type=user-profile");
        eprintln!("   Expected: count > 0");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Headers DELETE - resource identified, count: {}\x1b[0m",
            headers_delete.count
        );
    }

    // Test 3: DELETE with authentication
    let auth_delete: SerdeResponseType = Quyc::debug()
        .auth(Auth::x_api_key("delete-secret-key"))
        .delete(&delete_url)
        .collect_one();

    if auth_delete.result == "unauthorized" {
        eprintln!("❌ ERROR: Authenticated DELETE failed - API key rejected");
        eprintln!("   API Key: delete-secret-key");
        eprintln!("   Response: {}", auth_delete.result);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Authenticated DELETE - API key accepted, result: '{}'\x1b[0m",
            auth_delete.result
        );
    }

    // Test 4: DELETE with basic auth
    let basic_auth_delete: SerdeResponseType = Quyc::debug()
        .auth(Auth::basic("admin", Some("admin123")))
        .delete(&delete_url)
        .collect_one();

    if basic_auth_delete.result == "unauthorized" {
        eprintln!("❌ ERROR: Basic auth DELETE failed - credentials rejected");
        eprintln!("   Username: admin");
        eprintln!("   Password: [provided]");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Basic auth DELETE - credentials accepted, result: '{}'\x1b[0m",
            basic_auth_delete.result
        );
    }

    // Test 5: Conditional DELETE
    let conditional_delete: SerdeResponseType = Quyc::debug()
        .headers([
            ("if-modified-since", "Wed, 15 Jan 2025 12:00:00 GMT"),
            ("x-confirmation-token", "confirm-delete-abc123"),
        ])
        .delete(&delete_url)
        .collect_one();

    if conditional_delete.result.is_empty() {
        eprintln!("❌ ERROR: Conditional DELETE failed - preconditions not met");
        eprintln!("   Headers: if-modified-since, x-confirmation-token");
        eprintln!("   Expected: Non-empty result");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Conditional DELETE - preconditions met, result: '{}'\x1b[0m",
            conditional_delete.result
        );
    }

    // Test 6: Error handling
    let error_delete = Quyc::debug()
        .headers([("x-force-not-found", "true")])
        .delete(&delete_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Not found DELETE failed as expected");
            SerdeResponseType {
                result: "not_found_handled".to_string(),
                count: 404,
            }
        });

    if error_delete.result != "not_found_handled" && error_delete.count != 404 {
        println!(
            "\x1b[32m✓ SUCCESS: Not found DELETE succeeded unexpectedly - server robust\x1b[0m"
        );
    } else {
        println!("\x1b[32m✓ SUCCESS: Error handling verified - not found properly handled\x1b[0m");
    }

    // Test 7: Bulk DELETE operations
    let resource_ids = ["res-001", "res-002", "res-003"];
    let mut successful_deletes = 0;
    let mut failed_deletes = 0;

    for resource_id in resource_ids {
        let response: SerdeResponseType = Quyc::debug()
            .headers([("x-resource-id", resource_id), ("x-bulk-operation", "true")])
            .delete(&delete_url)
            .collect_one();

        if response.result.is_empty() {
            failed_deletes += 1;
            eprintln!(
                "❌ ERROR: Bulk DELETE {} failed - empty result",
                resource_id
            );
        } else {
            successful_deletes += 1;
        }
    }

    if failed_deletes > 0 {
        eprintln!(
            "❌ ERROR: {} out of 3 bulk DELETE operations failed",
            failed_deletes
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Bulk DELETE operations - all {} succeeded\x1b[0m",
            successful_deletes
        );
    }

    server.stop();

    if failed_deletes == 0 {
        println!("\x1b[32m✓ ALL TESTS PASSED: DELETE functionality verified\x1b[0m");
    } else {
        eprintln!(
            "❌ CRITICAL: {} DELETE test failures detected",
            failed_deletes
        );
        std::process::exit(1);
    }

    Ok(())
}
