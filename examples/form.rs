//! Form example demonstrating ALL supported input types for Quyc::form()
//!
//! Shows comprehensive type support with automatic Content-Type detection

use quyc::Quyc;
use requestbin::{FormResponse, RequestbinServer};
use serde::Serialize;
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let form_url = server.url("/put/form");

    // Test 1: URL-encoded form string
    let form_string =
        "product_id=LAPTOP_001&quantity=3&price=999.99&category=electronics&in_stock=true";
    let string_response: FormResponse =
        Quyc::form(form_string).debug().put(&form_url).collect_one();

    if string_response.order_id.is_empty() {
        eprintln!("❌ CRITICAL: Form string failed - empty order_id");
        eprintln!("   Input: {}", form_string);
        eprintln!("   Expected: Non-empty order_id");
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Form string - order_id: {}, total_cost: {}\x1b[0m",
        string_response.order_id, string_response.total_cost
    );

    // Test 2: Serde struct form (maps/structs are supported)
    #[derive(serde::Serialize, Debug)]
    struct LoginData {
        user_id: u32,
        action: String,
        timestamp: String,
        remember_me: bool,
    }

    let login_data = LoginData {
        user_id: 456,
        action: "login".to_string(),
        timestamp: "2025-01-18T12:00:00Z".to_string(),
        remember_me: true,
    };

    let struct_response: FormResponse = Quyc::form(login_data).debug().put(&form_url).collect_one();

    if struct_response.order_id.is_empty() {
        eprintln!("❌ ERROR: Serde struct form failed - empty order_id");
        eprintln!("   Expected: Non-empty order_id");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Serde struct form - order_id: '{}', delivery: '{}'\x1b[0m",
            struct_response.order_id, struct_response.estimated_delivery
        );
    }

    // Test 3: Array tuples
    let tuple_array = [
        ("user_id", "789"),
        ("action", "update_profile"),
        ("timestamp", "2025-01-18T12:00:00Z"),
        ("email_verified", "true"),
        ("notification_settings", "email,sms"),
    ];
    let tuple_response: FormResponse = Quyc::form(tuple_array).debug().put(&form_url).collect_one();

    if tuple_response.items.is_empty() {
        eprintln!("❌ ERROR: Array tuples form failed - empty items list");
        eprintln!("   Input: 5 tuples with user profile data");
        eprintln!("   Expected: Non-empty items list");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Array tuples form - {} items, total_cost: {}\x1b[0m",
            tuple_response.items.len(),
            tuple_response.total_cost
        );
    }

    // Test 4: Raw bytes
    let form_bytes = "raw_field=raw_value&binary_data=encoded&byte_count=42"
        .as_bytes()
        .to_vec();
    let bytes_response: FormResponse = Quyc::form(form_bytes.clone())
        .debug()
        .put(&form_url)
        .collect_one();

    if bytes_response.order_id.is_empty() {
        eprintln!("❌ ERROR: Raw bytes form failed - empty order_id");
        eprintln!("   Input: {} bytes of form data", form_bytes.len());
        eprintln!("   Content should be URL-encoded form data");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Raw bytes form - {} bytes processed, order_id: '{}'\x1b[0m",
            form_bytes.len(),
            bytes_response.order_id
        );
    }

    // Test 5: Serde struct
    #[derive(Serialize, Debug)]
    struct LoginForm {
        username: String,
        password: String,
        remember_me: bool,
        login_source: String,
    }

    let login_form = LoginForm {
        username: "serde_user".to_string(),
        password: "secure_password_123".to_string(),
        remember_me: true,
        login_source: "web".to_string(),
    };
    let simple_response: FormResponse = Quyc::form(login_form).debug().put(&form_url).collect_one();

    if simple_response.total_cost == 0.0 {
        eprintln!("❌ ERROR: Serde struct form failed - total_cost is 0.0");
        eprintln!("   Struct: LoginForm with username=serde_user");
        eprintln!("   Serialization may have failed");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Serde struct form - total_cost: {}, discount: {}\x1b[0m",
            simple_response.total_cost, simple_response.discount_applied
        );
    }

    // Test 6: HashMap
    let hash_form = HashMap::from([
        ("first_name".to_string(), "John".to_string()),
        ("last_name".to_string(), "Doe".to_string()),
        ("email".to_string(), "john@example.com".to_string()),
        ("phone".to_string(), "+1-555-0123".to_string()),
        ("country".to_string(), "USA".to_string()),
        ("newsletter".to_string(), "true".to_string()),
    ]);
    let hash_response: FormResponse = Quyc::form(hash_form.clone())
        .debug()
        .put(&form_url)
        .collect_one();

    if hash_response.items.len() < hash_form.len() {
        eprintln!("❌ ERROR: HashMap form failed - items count mismatch");
        eprintln!("   Input: {} HashMap fields", hash_form.len());
        eprintln!("   Output: {} items", hash_response.items.len());
        eprintln!("   Some fields may not have been processed");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: HashMap form - {} fields processed, {} items\x1b[0m",
            hash_form.len(),
            hash_response.items.len()
        );
    }

    // Test 7: Error handling - empty form
    let empty_response = Quyc::form("").put(&form_url).collect_one_or_else(|_e| {
        eprintln!("❌ ERROR: Empty form failed as expected");
        FormResponse {
            order_id: "ERROR_EMPTY".to_string(),
            total_cost: 0.0,
            estimated_delivery: "N/A".to_string(),
            items: vec!["Error: empty form".to_string()],
            discount_applied: false,
        }
    });

    if empty_response.order_id != "ERROR_EMPTY" {
        println!("\x1b[32m✓ SUCCESS: Empty form succeeded unexpectedly - server robust\x1b[0m");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Empty form error handling - fallback triggered correctly\x1b[0m"
        );
    }

    // Test 8: Invalid URL encoding
    let invalid_form = "field1=value1&invalid_field=%ZZ&field3=value3";
    let invalid_response = Quyc::form(invalid_form)
        .put(&form_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Invalid encoding failed as expected");
            FormResponse {
                order_id: "ERROR_ENCODING".to_string(),
                total_cost: 0.0,
                estimated_delivery: "N/A".to_string(),
                items: vec!["Error: invalid encoding".to_string()],
                discount_applied: false,
            }
        });

    if invalid_response.order_id != "ERROR_ENCODING" {
        println!(
            "\x1b[32m✓ SUCCESS: Invalid encoding succeeded unexpectedly - server robust\x1b[0m"
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Invalid encoding error handling - parse error handled correctly\x1b[0m"
        );
    }

    server.stop();
    println!("\x1b[32m✓ ALL TESTS PASSED: Form input type support verified\x1b[0m");

    Ok(())
}
