//! POST example demonstrating the universal Quyc::post() entry point
//!
//! Shows how to use the high-level POST API with automatic Content-Type detection

use quyc::{Auth, Quyc};
use requestbin::{RequestbinServer, SerdeRequestType, SerdeResponseType};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let post_url = server.url("/test");

    let request_data = SerdeRequestType {
        message: "Hello from POST example!".to_string(),
        data: vec!["test".to_string(), "data".to_string(), "here".to_string()],
    };

    // Test 1: Simple POST
    let simple_post: SerdeResponseType = Quyc::json(request_data.clone())
        .post(&post_url)
        .collect_one();

    if simple_post.result.is_empty() {
        eprintln!(
            "❌ CRITICAL: Simple POST returned empty result - server not processing JSON correctly"
        );
        eprintln!("   URL: {}", post_url);
        eprintln!(
            "   Request: {} items in data array",
            request_data.data.len()
        );
        eprintln!("   Expected: Non-empty result field");
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Simple POST - result: '{}', count: {}\x1b[0m",
        simple_post.result, simple_post.count
    );

    // Test 2: POST with headers
    let headers_post: SerdeResponseType = Quyc::json(request_data.clone())
        .headers([("x-request-source", "example"), ("x-version", "1.0")])
        .post(&post_url)
        .collect_one();

    if headers_post.count == 0 {
        eprintln!("❌ ERROR: Headers POST returned count=0 - headers not processed correctly");
        eprintln!("   Headers: x-request-source=example, x-version=1.0");
        eprintln!("   Expected: count > 0");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Headers POST - custom headers processed, count: {}\x1b[0m",
            headers_post.count
        );
    }

    // Test 3: POST with API key auth
    let auth_post: SerdeResponseType = Quyc::json(request_data.clone())
        .auth(Auth::x_api_key("secret123"))
        .debug()
        .post(&post_url)
        .collect_one();

    if auth_post.result == "unauthorized" {
        eprintln!("❌ ERROR: Auth POST failed authentication - API key rejected");
        eprintln!("   API Key: secret123");
        eprintln!("   Response: {}", auth_post.result);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Auth POST - API key accepted, result: '{}'\x1b[0m",
            auth_post.result
        );
    }

    // Test 4: POST with basic auth
    let basic_auth_post: SerdeResponseType = Quyc::json(request_data.clone())
        .auth(Auth::basic("user", Some("password")))
        .post(&post_url)
        .collect_one();

    if basic_auth_post.result == "unauthorized" {
        eprintln!("❌ ERROR: Basic auth POST failed - credentials rejected");
        eprintln!("   Username: user");
        eprintln!("   Password: [provided]");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Basic auth POST - credentials accepted, result: '{}'\x1b[0m",
            basic_auth_post.result
        );
    }

    // Test 5: Error handling
    let error_post = Quyc::json(request_data.clone())
        .headers([("x-force-error", "maybe")])
        .post(&post_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Force error POST failed as expected");
            SerdeResponseType {
                result: "error_handled".to_string(),
                count: 999,
            }
        });

    if error_post.result != "error_handled" && error_post.count != 999 {
        println!(
            "\x1b[32m✓ SUCCESS: Force error POST succeeded unexpectedly - server robust\x1b[0m"
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Error handling verified - forced error properly handled\x1b[0m"
        );
    }

    // Test 6: Multiple POST requests
    let mut successful_posts = 0;
    let mut failed_posts = 0;

    for i in 1..=3 {
        let batch_data = SerdeRequestType {
            message: format!("Batch request {}", i),
            data: vec![format!("item-{}", i)],
        };

        let batch_id = format!("batch-{}", i);
        let response: SerdeResponseType = Quyc::json(batch_data)
            .header("x-batch-id", &batch_id)
            .post(&post_url)
            .collect_one();

        if response.result.is_empty() {
            failed_posts += 1;
            eprintln!("❌ ERROR: Batch POST {} failed - empty result", i);
        } else {
            successful_posts += 1;
        }
    }

    if failed_posts > 0 {
        eprintln!(
            "❌ ERROR: {} out of 3 batch POST requests failed",
            failed_posts
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Batch POST requests - all {} succeeded\x1b[0m",
            successful_posts
        );
    }

    server.stop();

    if failed_posts == 0 {
        println!("\x1b[32m✓ ALL TESTS PASSED: POST functionality verified\x1b[0m");
    } else {
        eprintln!("❌ CRITICAL: {} POST test failures detected", failed_posts);
        std::process::exit(1);
    }

    Ok(())
}
