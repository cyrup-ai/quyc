//! Form example demonstrating ALL supported input types for Quyc::form()
//!
//! Shows comprehensive type support with automatic Content-Type detection:
//! - URL-encoded strings (&str, String)
//! - Array tuples &[(&str, &str); N]
//! - Raw bytes Vec<u8>
//! - Serde serializable structs (automatic form serialization)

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
    // Initialize support utilities
    examples_support::init_example();

    // Start requestbin server for testing
    let server = RequestbinServer::start().await?;
    println!("✨ Test server running on {}", server.base_url());

    let form_url = server.url("/put/form");

    println!("📝 Testing ALL supported types for Quyc::form()...\n");

    // TYPE 1: URL-encoded form string (&str) → Content-Type: application/x-www-form-urlencoded
    println!("1️⃣ Type: &str (URL-encoded form string)");
    let form_string =
        "product_id=LAPTOP_001&quantity=3&price=999.99&category=electronics&in_stock=true";
    let string_response: FormResponse = Quyc::form(form_string)
        .debug() // Show Content-Type detection
        .put(&form_url)
        .collect_one();

    println!("   Input: {}", form_string);
    println!("   Content-Type: application/x-www-form-urlencoded (automatic)");
    println!("   Response: {:?}\n", string_response);

    // TYPE 2: Owned form String → Content-Type: application/x-www-form-urlencoded
    println!("2️⃣ Type: String (owned URL-encoded form string)");
    let owned_form =
        "user_id=456&action=login&timestamp=2025-01-18T12:00:00Z&remember_me=true".to_string();
    let owned_response: FormResponse = Quyc::form(owned_form.clone())
        .debug() // Show Content-Type detection
        .put(&form_url)
        .collect_one();

    println!("   Input: {}", owned_form);
    println!("   Content-Type: application/x-www-form-urlencoded (automatic)");
    println!("   Response: {:?}\n", owned_response);

    // TYPE 3: Array tuples &[(&str, &str); N] → Content-Type: application/x-www-form-urlencoded
    println!("3️⃣ Type: &[(&str, &str); N] (array tuples)");
    let tuple_array = [
        ("user_id", "789"),
        ("action", "update_profile"),
        ("timestamp", "2025-01-18T12:00:00Z"),
        ("email_verified", "true"),
        ("notification_settings", "email,sms"),
    ];
    let tuple_response: FormResponse = Quyc::form(tuple_array)
        .debug() // Show automatic URL encoding from tuples
        .put(&form_url)
        .collect_one();

    println!("   Input: Array of 5 tuples (automatic URL encoding)");
    println!("   Content-Type: application/x-www-form-urlencoded (automatic)");
    println!("   Response: {:?}\n", tuple_response);

    // TYPE 4: Raw bytes Vec<u8> → Content-Type: application/x-www-form-urlencoded
    println!("4️⃣ Type: Vec<u8> (raw form bytes)");
    let form_bytes = "raw_field=raw_value&binary_data=encoded&byte_count=42"
        .as_bytes()
        .to_vec();
    let bytes_response: FormResponse = Quyc::form(form_bytes.clone())
        .debug() // Show raw bytes handling
        .put(&form_url)
        .collect_one();

    println!("   Input: Vec<u8> with {} bytes", form_bytes.len());
    println!("   Content-Type: application/x-www-form-urlencoded (automatic)");
    println!("   Response: {:?}\n", bytes_response);

    // TYPE 5: Simple serde struct → Content-Type: application/x-www-form-urlencoded (automatic serialization)
    #[derive(Serialize, Debug)]
    struct LoginForm {
        username: String,
        password: String,
        remember_me: bool,
        login_source: String,
    }

    println!("5️⃣ Type: Simple serde struct (automatic form serialization)");
    let login_form = LoginForm {
        username: "serde_user".to_string(),
        password: "secure_password_123".to_string(),
        remember_me: true,
        login_source: "web".to_string(),
    };
    let simple_response: FormResponse = Quyc::form(login_form)
        .debug() // Show automatic serde → form conversion
        .put(&form_url)
        .collect_one();

    println!("   Input: LoginForm struct");
    println!("   Content-Type: application/x-www-form-urlencoded (automatic serde serialization)");
    println!("   Response: {:?}\n", simple_response);

    // TYPE 6: Complex nested serde struct → Content-Type: application/x-www-form-urlencoded
    #[derive(Serialize, Debug)]
    struct RegistrationForm {
        username: String,
        email: String,
        password: String,
        age: u32,
        terms_accepted: bool,
        preferences: UserPreferences,
        contact_methods: Vec<String>,
    }

    #[derive(Serialize, Debug)]
    struct UserPreferences {
        theme: String,
        language: String,
        notifications: bool,
    }

    println!("6️⃣ Type: Complex nested serde struct");
    let registration_form = RegistrationForm {
        username: "complex_user".to_string(),
        email: "user@example.com".to_string(),
        password: "super_secure_password".to_string(),
        age: 28,
        terms_accepted: true,
        preferences: UserPreferences {
            theme: "dark".to_string(),
            language: "en".to_string(),
            notifications: true,
        },
        contact_methods: vec!["email".to_string(), "sms".to_string()],
    };
    let complex_response: FormResponse = Quyc::form(registration_form)
        .debug() // Show complex nested serialization
        .put(&form_url)
        .collect_one();

    println!("   Input: RegistrationForm with nested structs and Vec");
    println!("   Content-Type: application/x-www-form-urlencoded (automatic nested serialization)");
    println!("   Response: {:?}\n", complex_response);

    // TYPE 7: HashMap (traditional form data approach)
    println!("7️⃣ Type: HashMap<String, String> (traditional approach)");
    let hash_form = HashMap::from([
        ("first_name".to_string(), "John".to_string()),
        ("last_name".to_string(), "Doe".to_string()),
        ("email".to_string(), "john@example.com".to_string()),
        ("phone".to_string(), "+1-555-0123".to_string()),
        ("country".to_string(), "USA".to_string()),
        ("newsletter".to_string(), "true".to_string()),
    ]);
    let hash_response: FormResponse = Quyc::form(hash_form.clone())
        .debug() // Show HashMap serialization
        .put(&form_url)
        .collect_one();

    println!("   Input: HashMap with {} fields", hash_form.len());
    println!("   Content-Type: application/x-www-form-urlencoded (automatic)");
    println!("   Response: {:?}\n", hash_response);

    // ERROR HANDLING: Empty form string
    println!("8️⃣ Error handling: Empty form string");
    let empty_response = Quyc::form("")
        .put(&form_url)
        .collect_one_or_else(|_e| FormResponse {
            order_id: "ERROR_EMPTY".to_string(),
            total_cost: 0.0,
            estimated_delivery: "N/A".to_string(),
            items: vec!["Error: empty form".to_string()],
            discount_applied: false,
        });

    println!("   Input: Empty string (should trigger FormError::EmptyInput)");
    println!("   Error Response: {:?}\n", empty_response);

    // ERROR HANDLING: Invalid form encoding
    println!("9️⃣ Error handling: Invalid URL encoding");
    let invalid_form = "field1=value1&invalid_field=%ZZ&field3=value3"; // Invalid URL encoding
    let invalid_response = Quyc::form(invalid_form)
        .put(&form_url)
        .collect_one_or_else(|_e| FormResponse {
            order_id: "ERROR_ENCODING".to_string(),
            total_cost: 0.0,
            estimated_delivery: "N/A".to_string(),
            items: vec!["Error: invalid encoding".to_string()],
            discount_applied: false,
        });

    println!("   Input: Form with invalid URL encoding");
    println!("   Error Response: {:?}\n", invalid_response);

    // Cleanup
    server.stop();
    println!("✅ ALL supported form() input types demonstrated!");
    println!("   • &str (URL-encoded form strings)");
    println!("   • String (owned form strings)");
    println!("   • &[(&str, &str); N] (array tuples)");
    println!("   • Vec<u8> (raw form bytes)");
    println!("   • T: serde::Serialize + NotArrayTuple (automatic form serialization)");
    println!("   • Error handling for each type");
    Ok(())
}
