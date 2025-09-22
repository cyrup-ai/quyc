//! DELETE example demonstrating the universal Quyc::delete() entry point
//!
//! Shows how to use the high-level DELETE API for resource removal

use quyc::{Quyc, Auth};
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

    println!("🗑️ Testing DELETE patterns with universal Quyc::delete()...\n");

    // Using hello endpoint as a target (in real usage, would be specific resource endpoints)
    let delete_url = server.url("/hello");

    // 1. Simple DELETE
    println!("1️⃣ Simple DELETE request:");
    let simple_delete: SerdeResponseType = Quyc::delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", simple_delete);

    // 2. DELETE with headers for resource identification
    println!("2️⃣ DELETE with resource identification headers:");
    let headers_delete: SerdeResponseType = Quyc::debug()
        .headers([
            ("x-resource-id", "user-12345"),
            ("x-resource-type", "user-profile"),
            ("if-match", "etag-abcdef")
        ])
        .delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", headers_delete);

    // 3. DELETE with authentication
    println!("3️⃣ DELETE with authentication:");
    let auth_delete: SerdeResponseType = Quyc::debug()
        .auth(Auth::x_api_key("delete-secret-key"))
        .delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", auth_delete);

    // 4. DELETE with basic auth
    println!("4️⃣ DELETE with basic authentication:");
    let basic_auth_delete: SerdeResponseType = Quyc::debug()
        .auth(Auth::basic("admin", Some("admin123")))
        .delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", basic_auth_delete);

    // 5. Conditional DELETE with preconditions
    println!("5️⃣ Conditional DELETE with preconditions:");
    let conditional_delete: SerdeResponseType = Quyc::debug()
        .headers([
            ("if-modified-since", "Wed, 15 Jan 2025 12:00:00 GMT"),
            ("x-confirmation-token", "confirm-delete-abc123")
        ])
        .delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", conditional_delete);

    // 6. DELETE with error handling
    println!("6️⃣ DELETE with error handling:");
    let error_delete = Quyc::debug()
        .headers([("x-force-not-found", "true")])
        .delete(&delete_url)
        .collect_one_or_else(|_e| SerdeResponseType {
            result: "resource_not_found".to_string(),
            count: 404,
        });
    
    println!("   Response: {:?}\n", error_delete);

    // 7. Equivalent fluent builder pattern
    println!("7️⃣ Equivalent using fluent builder pattern:");
    let fluent_delete: SerdeResponseType = Quyc::debug()
        .headers([("x-fluent", "true")])
        .delete(&delete_url)
        .collect_one();
    
    println!("   Response: {:?}\n", fluent_delete);

    // 8. Bulk DELETE operations
    println!("8️⃣ Bulk DELETE operations:");
    let resource_ids = ["res-001", "res-002", "res-003"];
    
    for resource_id in resource_ids {
        let response: SerdeResponseType = Quyc::debug()
            .headers([
                ("x-resource-id", resource_id),
                ("x-bulk-operation", "true")
            ])
            .delete(&delete_url)
            .collect_one();
        
        println!("   Deleted {}: {:?}", resource_id, response);
    }

    // Cleanup
    server.stop();
    println!("\n✅ All DELETE patterns demonstrated!");
    Ok(())
}