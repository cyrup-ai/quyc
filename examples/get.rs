//! GET example demonstrating the universal Quyc::get() entry point
//!
//! Shows how to use the high-level GET API with proper response handling

use quyc::{Quyc, Auth};
use quyc::builder::core::ContentType;
use requestbin::{RequestbinServer, SerdeResponseType};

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

    let _hello_url = server.url("/hello");
    let json_url = server.url("/json");

    println!("🔍 Testing GET patterns with universal Quyc::get()...\n");

    // 1. Simple GET using universal entry point - JSON endpoint
    println!("1️⃣ Simple Quyc::get() - direct URL access:");
    let simple_get: SerdeResponseType = Quyc::get(&json_url)
        .collect_one();
    
    println!("   Response: {:?}\n", simple_get);

    // 2. GET with headers
    println!("2️⃣ GET with custom headers:");
    let headers_get: SerdeResponseType = Quyc::debug()
        .headers([("user-agent", "quyc-example/1.0"), ("x-custom", "test")])
        .get(&json_url)
        .collect_one();
    
    println!("   Response: {:?}\n", headers_get);

    // 3. GET with authentication
    println!("3️⃣ GET with API key authentication:");
    let auth_get: SerdeResponseType = Quyc::debug()
        .auth(Auth::x_api_key("secret123"))
        .get(&json_url)
        .collect_one();
    
    println!("   Response: {:?}\n", auth_get);

    // 4. GET with Accept header specification
    println!("4️⃣ GET with explicit Accept header:");
    let accept_get: SerdeResponseType = Quyc::debug()
        .accept(ContentType::ApplicationJson)
        .get(&json_url)
        .collect_one();
    
    println!("   Response: {:?}\n", accept_get);

    // 5. GET with timeout and error handling
    println!("5️⃣ GET with error handling:");
    let error_get = Quyc::debug()
        .headers([("x-timeout", "1ms")]) // Force potential timeout
        .get(&json_url)
        .collect_one_or_else(|_e| SerdeResponseType {
            result: "timeout_error".to_string(),
            count: 0,
        });
    
    println!("   Response: {:?}\n", error_get);

    // 6. Equivalent fluent builder pattern for comparison
    println!("6️⃣ Equivalent using fluent builder pattern:");
    let fluent_get: SerdeResponseType = Quyc::debug()
        .headers([("x-fluent", "true")])
        .get(&json_url)
        .collect_one();
    
    println!("   Response: {:?}\n", fluent_get);

    // 7. Multiple GET requests in sequence
    println!("7️⃣ Multiple GET requests:");
    for i in 1..=3 {
        let request_id = format!("req-{}", i);
        let response: SerdeResponseType = Quyc::debug()
            .header("x-request-id", &request_id)
            .get(&json_url)
            .collect_one();
        println!("   Request {}: {:?}", i, response);
    }

    // Cleanup
    server.stop();
    println!("\n✅ All GET patterns demonstrated!");
    Ok(())
}