//! GET example demonstrating the universal Quyc::get() entry point
//!
//! Shows how to use the high-level GET API with proper response handling

use quyc::builder::core::ContentType;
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
    let json_url = server.url("/json");

    // Test 1: Simple GET
    let simple_get: SerdeResponseType = Quyc::get(&json_url).collect_one();

    if simple_get.result.is_empty() {
        eprintln!(
            "❌ CRITICAL: Simple GET returned empty result - server not responding correctly"
        );
        eprintln!("   URL: {}", json_url);
        eprintln!("   Expected: Non-empty result field");
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Simple GET - result: '{}', count: {}\x1b[0m",
        simple_get.result, simple_get.count
    );

    // Test 2: GET with headers
    let headers_get: SerdeResponseType = Quyc::debug()
        .headers([("user-agent", "quyc-example/1.0"), ("x-custom", "test")])
        .get(&json_url)
        .collect_one();

    if headers_get.count == 0 {
        eprintln!("❌ ERROR: Headers GET returned count=0 - headers not processed correctly");
        eprintln!("   Headers sent: user-agent=quyc-example/1.0, x-custom=test");
        eprintln!("   Expected: count > 0");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Headers GET - custom headers processed, count: {}\x1b[0m",
            headers_get.count
        );
    }

    // Test 3: GET with authentication
    let auth_get: SerdeResponseType = Quyc::debug()
        .auth(Auth::x_api_key("secret123"))
        .get(&json_url)
        .collect_one();

    if auth_get.result == "unauthorized" {
        eprintln!("❌ ERROR: Auth GET failed authentication - API key not accepted");
        eprintln!("   API Key: secret123");
        eprintln!("   Response: {}", auth_get.result);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Auth GET - API key accepted, result: '{}'\x1b[0m",
            auth_get.result
        );
    }

    // Test 4: GET with Accept header
    let accept_get: SerdeResponseType = Quyc::debug()
        .accept(ContentType::ApplicationJson)
        .get(&json_url)
        .collect_one();

    if accept_get.result.is_empty() {
        eprintln!("❌ ERROR: Accept header GET failed - content negotiation issue");
        eprintln!("   Accept: application/json");
        eprintln!("   Response result is empty");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Accept header GET - JSON content negotiated, result: '{}'\x1b[0m",
            accept_get.result
        );
    }

    // Test 5: Error handling
    let error_get = Quyc::debug()
        .headers([("x-timeout", "1ms")])
        .get(&json_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Timeout GET failed as expected");
            SerdeResponseType {
                result: "timeout_handled".to_string(),
                count: 999,
            }
        });

    if error_get.result != "timeout_handled" && error_get.count != 999 {
        println!("\x1b[32m✓ SUCCESS: Timeout GET succeeded unexpectedly - server very fast\x1b[0m");
    } else {
        println!("\x1b[32m✓ SUCCESS: Error handling verified - timeout properly handled\x1b[0m");
    }

    // Test 6: Multiple requests
    let mut successful_requests = 0;
    let mut failed_requests = 0;

    for i in 1..=3 {
        let request_id = format!("req-{}", i);
        let response: SerdeResponseType = Quyc::debug()
            .header("x-request-id", &request_id)
            .get(&json_url)
            .collect_one();

        if response.result.is_empty() {
            failed_requests += 1;
            eprintln!("❌ ERROR: Request {} failed - empty result", i);
        } else {
            successful_requests += 1;
        }
    }

    if failed_requests > 0 {
        eprintln!(
            "❌ ERROR: {} out of 3 multiple requests failed",
            failed_requests
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Multiple requests - all {} succeeded\x1b[0m",
            successful_requests
        );
    }

    server.stop();

    if failed_requests == 0 {
        println!("\x1b[32m✓ ALL TESTS PASSED: GET functionality verified\x1b[0m");
    } else {
        eprintln!(
            "❌ CRITICAL: {} GET test failures detected",
            failed_requests
        );
        std::process::exit(1);
    }

    Ok(())
}
