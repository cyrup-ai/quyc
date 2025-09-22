//! PUT example demonstrating the universal Quyc::put() entry point
//!
//! Shows how to use the high-level PUT API with different content types

use std::collections::HashMap;
use quyc::{Quyc, Auth};
use requestbin::{RequestbinServer, JsonRequest, JsonResponse, BinaryRequest, BinaryResponse, FormResponse};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main()).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize support utilities
    examples_support::init_example();

    // Start requestbin server for testing
    let server = RequestbinServer::start().await?;
    println!("✨ Test server running on {}", server.base_url());

    println!("🔄 Testing PUT patterns with universal Quyc::put()...\n");

    // 1. PUT with JSON data
    println!("1️⃣ PUT with JSON data - JsonRequest -> JsonResponse:");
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
        .debug() // Show Content-Type detection
        .put(&json_url)
        .collect_one();
    
    println!("   Request: {:#?}", json_request);
    println!("   Response: {:#?}\n", json_response);

    // 2. PUT with form data
    println!("2️⃣ PUT with form data - automatic form detection:");
    let form_params = HashMap::from([
        ("product_id".to_string(), "DESKTOP_002".to_string()),
        ("quantity".to_string(), "2".to_string()),
        ("price".to_string(), "1299.99".to_string()),
        ("category".to_string(), "computers".to_string()),
        ("warranty".to_string(), "3-years".to_string()),
    ]);

    let form_url = server.url("/put/form");
    let form_response: FormResponse = Quyc::json(form_params.clone())
        .debug() // Show form Content-Type detection
        .put(&form_url)
        .collect_one();
    
    println!("   Form Data: {:#?}", form_params);
    println!("   Response: {:#?}\n", form_response);

    // 3. PUT with binary/metadata request
    println!("3️⃣ PUT with binary metadata:");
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
    
    println!("   Request: {:#?}", binary_request);
    println!("   Response: {:#?}\n", binary_response);

    // 4. PUT with authentication
    println!("4️⃣ PUT with authentication:");
    let auth_response: JsonResponse = Quyc::json(json_request.clone())
        .auth(Auth::x_api_key("secret-put-key"))
        .put(&json_url)
        .collect_one();
    
    println!("   Response: {:#?}\n", auth_response);

    // 5. PUT with error handling
    println!("5️⃣ PUT with error handling:");
    let error_response = Quyc::json(json_request.clone())
        .headers([("x-simulate-error", "true")])
        .put(&json_url)
        .collect_one_or_else(|_e| JsonResponse {
            success: false,
            user_id: 0,
            created_at: "error".to_string(),
            roles: vec!["error".to_string()],
            settings: HashMap::new(),
        });
    
    println!("   Error Response: {:#?}\n", error_response);

    // 6. Equivalent fluent builder pattern
    println!("6️⃣ Equivalent using fluent builder pattern:");
    let fluent_response: JsonResponse = Quyc::json(json_request)
        .headers([("x-fluent", "true")])
        .put(&json_url)
        .collect_one();
    
    println!("   Response: {:#?}\n", fluent_response);

    // Cleanup
    server.stop();
    println!("✅ All PUT patterns demonstrated!");
    Ok(())
}