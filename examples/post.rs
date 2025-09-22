//! POST example demonstrating the universal Quyc::post() entry point
//!
//! Shows how to use the high-level POST API with automatic Content-Type detection

use quyc::{Quyc, Auth};
use requestbin::{RequestbinServer, SerdeRequestType, SerdeResponseType};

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

    let post_url = server.url("/test");

    println!("🚀 Testing POST patterns with universal Quyc::post()...\n");

    // Test data
    let request_data = SerdeRequestType {
        message: "Hello from POST example!".to_string(),
        data: vec!["test".to_string(), "data".to_string(), "here".to_string()],
    };

    // 1. Simple POST using restored API
    println!("1️⃣ Quyc::json(data).post() pattern:");
    let simple_post: SerdeResponseType = Quyc::json(request_data.clone())
        .post(&post_url)
        .collect_one();
    
    println!("   Request: {:#?}", request_data);
    println!("   Response: {:?}\n", simple_post);

    // 2. POST with additional headers
    println!("2️⃣ POST with custom headers:");
    let headers_post: SerdeResponseType = Quyc::json(request_data.clone())
        .headers([("x-request-source", "example"), ("x-version", "1.0")])
        .post(&post_url)
        .collect_one();
    
    println!("   Response: {:?}\n", headers_post);

    // 3. POST with authentication
    println!("3️⃣ POST with authentication:");
    let auth_post: SerdeResponseType = Quyc::json(request_data.clone())
        .auth(Auth::x_api_key("secret123"))
        .debug() // Show headers in logs
        .post(&post_url)
        .collect_one();
    
    println!("   Response: {:?}\n", auth_post);

    // 4. POST with basic auth
    println!("4️⃣ POST with basic authentication:");
    let basic_auth_post: SerdeResponseType = Quyc::json(request_data.clone())
        .auth(Auth::basic("user", Some("password")))
        .post(&post_url)
        .collect_one();
    
    println!("   Response: {:?}\n", basic_auth_post);

    // 5. POST with error handling
    println!("5️⃣ POST with error handling:");
    let error_post = Quyc::json(request_data.clone())
        .headers([("x-force-error", "maybe")])
        .post(&post_url)
        .collect_one_or_else(|_e| SerdeResponseType {
            result: "error_fallback".to_string(),
            count: 999,
        });
    
    println!("   Response: {:?}\n", error_post);

    // 6. Equivalent fluent builder pattern for comparison
    println!("6️⃣ Equivalent using fluent builder pattern:");
    let fluent_post: SerdeResponseType = Quyc::json(request_data.clone())
        .headers([("x-fluent", "true")])
        .post(&post_url)
        .collect_one();
    
    println!("   Response: {:?}\n", fluent_post);

    // 7. Multiple POST requests with different data
    println!("7️⃣ Multiple POST requests:");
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
        
        println!("   Batch {}: {:?}", i, response);
    }

    // Cleanup
    server.stop();
    println!("\n✅ All POST patterns demonstrated!");
    Ok(())
}