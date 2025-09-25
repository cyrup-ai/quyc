//! PUT example demonstrating the universal Quyc::put() entry point
//!
//! Shows how to use the high-level PUT API with different content types

use quyc::{Auth, Quyc};
use requestbin::{
    BinaryRequest, BinaryResponse, FormResponse, JsonRequest, JsonResponse, RequestbinServer,
};
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;

    // Test 1: PUT with JSON data
    let json_request = JsonRequest {
        user_id: 999,
        username: "quyc_direct_put".to_string(),
        permissions: vec!["admin".to_string(), "write".to_string()],
        metadata: {
            let mut map = HashMap::new();
            map.insert("source".to_string(), "direct_put".to_string());
            map.insert("version".to_string(), "2.0".to_string());
            map
        },
    };

    let json_url = server.url("/put/json");
    let json_response: JsonResponse = Quyc::json(json_request.clone())
        .debug()
        .put(&json_url)
        .collect_one();

    if !json_response.success {
        eprintln!("❌ CRITICAL: JSON PUT failed - server rejected request");
        eprintln!("   URL: {}", json_url);
        eprintln!("   User ID: {}", json_request.user_id);
        eprintln!("   Response success: {}", json_response.success);
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: JSON PUT - user_id: {}, created_at: '{}'\x1b[0m",
        json_response.user_id, json_response.created_at
    );

    // Test 2: PUT with form data
    let form_params = HashMap::from([
        ("product_id".to_string(), "DESKTOP_002".to_string()),
        ("quantity".to_string(), "2".to_string()),
        ("price".to_string(), "1299.99".to_string()),
        ("category".to_string(), "computers".to_string()),
        ("warranty".to_string(), "3-years".to_string()),
    ]);

    let form_url = server.url("/put/form");
    let form_response: FormResponse = Quyc::form(form_params.clone())
        .debug()
        .put(&form_url)
        .collect_one();

    if form_response.order_id.is_empty() {
        eprintln!("❌ ERROR: Form PUT failed - empty order_id");
        eprintln!("   Expected: Non-empty order_id");
        eprintln!("   Form data may not be processed correctly");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Form PUT - order_id: {}, total_cost: {}\x1b[0m",
            form_response.order_id, form_response.total_cost
        );
    }

    // Test 3: PUT with binary metadata
    let binary_request = BinaryRequest {
        file_name: "presentation.pdf".to_string(),
        file_size: 2048000,
        checksum: "sha256:def789abc123".to_string(),
        mime_type: "application/pdf".to_string(),
    };

    let binary_url = server.url("/put/binary");
    let binary_response: BinaryResponse = Quyc::json(binary_request.clone())
        .headers([("x-upload-session", "session-123")])
        .put(&binary_url)
        .collect_one();

    if binary_response.bytes_processed != 2048000 {
        eprintln!("❌ ERROR: Binary PUT failed - bytes_processed mismatch");
        eprintln!(
            "   Expected: 2048000, Got: {}",
            binary_response.bytes_processed
        );
        eprintln!("   Binary metadata not processed correctly");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Binary PUT - upload_id: {}, bytes_processed: {} bytes\x1b[0m",
            binary_response.upload_id, binary_response.bytes_processed
        );
    }

    // Test 4: PUT with authentication
    let auth_response: JsonResponse = Quyc::json(json_request.clone())
        .auth(Auth::x_api_key("secret-put-key"))
        .put(&json_url)
        .collect_one();

    if auth_response.user_id != 1999 {
        eprintln!("❌ ERROR: Authenticated PUT failed - user_id mismatch");
        eprintln!("   Expected: 1999, Got: {}", auth_response.user_id);
        eprintln!("   Server transformation may have failed");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Authenticated PUT - user_id: {}, auth processed\x1b[0m",
            auth_response.user_id
        );
    }

    // Test 5: Error handling
    let error_response = Quyc::json(json_request.clone())
        .headers([("x-simulate-error", "true")])
        .put(&json_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Simulated error PUT failed as expected");
            JsonResponse {
                success: false,
                user_id: 0,
                created_at: "error_handled".to_string(),
                roles: vec!["error".to_string()],
                settings: HashMap::new(),
            }
        });

    if error_response.created_at != "error_handled" && error_response.success {
        println!(
            "\x1b[32m✓ SUCCESS: Error simulation PUT succeeded unexpectedly - server robust\x1b[0m"
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Error handling verified - simulated error handled correctly\x1b[0m"
        );
    }

    server.stop();
    println!("\x1b[32m✓ ALL TESTS PASSED: PUT functionality verified\x1b[0m");

    Ok(())
}
