//! PATCH example demonstrating the universal Quyc::patch() entry point
//!
//! Shows how to use the high-level PATCH API for partial updates

use quyc::{Quyc, Auth};
use requestbin::{RequestbinServer, BinaryRequest, SerdeResponseType};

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

    println!("🔧 Testing PATCH patterns with universal Quyc::patch()...\n");

    // 1. Simple PATCH with binary metadata (reusing binary endpoint for demo)
    println!("1️⃣ Simple PATCH with metadata update:");
    let patch_data = BinaryRequest {
        file_name: "updated-document.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-abc123".to_string(),
        mime_type: "text/plain".to_string(),
    };

    let patch_url = server.url("/put/binary"); // Reuse binary endpoint
    let patch_response: SerdeResponseType = Quyc::json(&patch_data)
        .debug() // Show Content-Type detection
        .patch(&patch_url)
        .collect_one();
    
    println!("   PATCH Data: {:#?}", patch_data);
    println!("   Response: {:?}\n", patch_response);

    // 2. PATCH with custom headers
    println!("2️⃣ PATCH with custom headers:");
    let patch_data2 = BinaryRequest {
        file_name: "updated-document-2.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-def456".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let headers_patch: SerdeResponseType = Quyc::json(patch_data2)
        .headers([
            ("x-patch-operation", "partial-update"),
            ("x-resource-version", "v2.1"),
            ("if-match", "etag-12345")
        ])
        .patch(&patch_url)
        .collect_one();
    
    println!("   Response: {:?}\n", headers_patch);

    // 3. PATCH with authentication
    println!("3️⃣ PATCH with authentication:");
    let patch_data3 = BinaryRequest {
        file_name: "authenticated-document.txt".to_string(),
        file_size: 1024,
        checksum: "patch-checksum-ghi789".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let auth_patch: SerdeResponseType = Quyc::json(patch_data3)
        .auth(Auth::x_api_key("patch-secret-key"))
        .patch(&patch_url)
        .collect_one();
    
    println!("   Response: {:?}\n", auth_patch);

    // 4. PATCH for incremental updates
    println!("4️⃣ PATCH for incremental file size update:");
    let incremental_patch = BinaryRequest {
        file_name: "growing-file.log".to_string(),
        file_size: 2048, // Increased size
        checksum: "incremental-abc456".to_string(),
        mime_type: "text/plain".to_string(),
    };

    let incremental_response: SerdeResponseType = Quyc::json(incremental_patch)
        .headers([("x-update-type", "incremental")])
        .patch(&patch_url)
        .collect_one();
    
    println!("   Response: {:?}\n", incremental_response);

    // 5. PATCH with error handling
    println!("5️⃣ PATCH with error handling:");
    let patch_data5 = BinaryRequest {
        file_name: "error-test.txt".to_string(),
        file_size: 1024,
        checksum: "error-checksum-jkl012".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let error_patch = Quyc::json(patch_data5)
        .headers([("x-force-conflict", "true")])
        .patch(&patch_url)
        .collect_one_or_else(|_e| SerdeResponseType {
            result: "patch_conflict".to_string(),
            count: 409, // Conflict status code
        });
    
    println!("   Response: {:?}\n", error_patch);

    // 6. Equivalent fluent builder pattern
    println!("6️⃣ Equivalent using fluent builder pattern:");
    let patch_data6 = BinaryRequest {
        file_name: "fluent-document.txt".to_string(),
        file_size: 1024,
        checksum: "fluent-checksum-mno345".to_string(),
        mime_type: "text/plain".to_string(),
    };
    let fluent_patch: SerdeResponseType = Quyc::json(patch_data6)
        .headers([("x-fluent", "true")])
        .patch(&patch_url)
        .collect_one();
    
    println!("   Response: {:?}\n", fluent_patch);

    // 7. Multiple PATCH operations
    println!("7️⃣ Multiple PATCH operations:");
    for i in 1..=3 {
        let batch_patch = BinaryRequest {
            file_name: format!("batch-file-{}.txt", i),
            file_size: 512 * i as u64,
            checksum: format!("batch-{}-checksum", i),
            mime_type: "text/plain".to_string(),
        };
        
        let batch_header_value = format!("batch-{}", i);
        let response: SerdeResponseType = Quyc::json(batch_patch)
            .header("x-batch-operation", &batch_header_value)
            .patch(&patch_url)
            .collect_one();
        
        println!("   Batch {}: {:?}", i, response);
    }

    // Cleanup
    server.stop();
    println!("\n✅ All PATCH patterns demonstrated!");
    Ok(())
}