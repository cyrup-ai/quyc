//! Body example demonstrating ALL supported input types for Quyc::body()
//!
//! Shows comprehensive type support with automatic Content-Type detection:
//! - Plain text (&str, String) → text/plain
//! - Binary data (Bytes, Vec<u8>, &[u8]) → application/octet-stream  
//! - Serde structs (JSON fallback) → application/json

use bytes::Bytes;
use quyc::Quyc;
use requestbin::{JsonResponse, RequestbinServer};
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

    let body_url = server.url("/put/body");

    println!("🔧 Testing ALL supported types for Quyc::body()...\n");

    // TYPE 1: Plain text string (&str) → Content-Type: text/plain
    println!("1️⃣ Type: &str (plain text)");
    let text_content =
        "This is plain text content for the request body. It can contain any text data.";
    let text_response: JsonResponse = Quyc::body(text_content)
        .debug() // Show Content-Type detection
        .put(&body_url)
        .collect_one();

    println!("   Input: Plain text string ({} chars)", text_content.len());
    println!("   Content-Type: text/plain (automatic)");
    println!("   Response: {:?}\n", text_response);

    // TYPE 2: Owned String → Content-Type: text/plain
    println!("2️⃣ Type: String (owned plain text)");
    let owned_text = format!(
        "Owned string content with dynamic data: timestamp={}, user_id={}",
        chrono::Utc::now().timestamp(),
        12345
    );
    let owned_response: JsonResponse = Quyc::body(owned_text.clone())
        .debug() // Show Content-Type detection
        .put(&body_url)
        .collect_one();

    println!("   Input: {}", owned_text);
    println!("   Content-Type: text/plain (automatic)");
    println!("   Response: {:?}\n", owned_response);

    // TYPE 3: Bytes → Content-Type: application/octet-stream
    println!("3️⃣ Type: Bytes (binary data)");
    let binary_data = Bytes::from_static(b"\x00\x01\x02\x03Hello\xFF\xFE\xFD\xFC");
    let bytes_response: JsonResponse = Quyc::body(binary_data.clone())
        .debug() // Show binary data handling
        .put(&body_url)
        .collect_one();

    println!(
        "   Input: Bytes with {} bytes (includes binary data)",
        binary_data.len()
    );
    println!("   Content-Type: application/octet-stream (automatic)");
    println!("   Response: {:?}\n", bytes_response);

    // TYPE 4: Vec<u8> → Content-Type: application/octet-stream
    println!("4️⃣ Type: Vec<u8> (byte vector)");
    let byte_vector = vec![
        0x48, 0x65, 0x6C, 0x6C, 0x6F, 0x20, 0x57, 0x6F, 0x72, 0x6C, 0x64, 0x21,
    ]; // "Hello World!"
    let vector_response: JsonResponse = Quyc::body(byte_vector.clone())
        .debug() // Show Vec<u8> handling
        .put(&body_url)
        .collect_one();

    println!("   Input: Vec<u8> with {} bytes", byte_vector.len());
    println!("   Content-Type: application/octet-stream (automatic)");
    println!("   Response: {:?}\n", vector_response);

    // TYPE 5: &[u8] → Content-Type: application/octet-stream
    println!("5️⃣ Type: &[u8] (byte slice)");
    let byte_slice: &[u8] = b"Binary slice data with special chars: \x01\x02\x03\x04";
    let slice_response: JsonResponse = Quyc::body(byte_slice)
        .debug() // Show byte slice handling
        .put(&body_url)
        .collect_one();

    println!("   Input: &[u8] with {} bytes", byte_slice.len());
    println!("   Content-Type: application/octet-stream (automatic)");
    println!("   Response: {:?}\n", slice_response);

    // TYPE 6: Simple serde struct (JSON fallback) → Content-Type: application/json
    #[derive(Serialize, Debug)]
    struct ApiRequest {
        action: String,
        user_id: u32,
        timestamp: i64,
        data: String,
    }

    println!("6️⃣ Type: Simple serde struct (JSON fallback)");
    let api_request = ApiRequest {
        action: "update_profile".to_string(),
        user_id: 999,
        timestamp: chrono::Utc::now().timestamp(),
        data: "Profile update data".to_string(),
    };
    let api_response: JsonResponse = Quyc::json(api_request)
        .debug() // Show JSON fallback for serde types
        .put(&body_url)
        .collect_one();

    println!("   Input: ApiRequest struct");
    println!("   Content-Type: application/json (JSON fallback for serde types)");
    println!("   Response: {:?}\n", api_response);

    // TYPE 7: Complex nested serde struct → Content-Type: application/json
    #[derive(Serialize, Debug)]
    struct ComplexPayload {
        metadata: PayloadMetadata,
        content: Vec<ContentItem>,
        settings: HashMap<String, String>,
        created_at: String,
    }

    #[derive(Serialize, Debug)]
    struct PayloadMetadata {
        version: String,
        source: String,
        encoding: String,
    }

    #[derive(Serialize, Debug)]
    struct ContentItem {
        id: u32,
        name: String,
        active: bool,
    }

    println!("7️⃣ Type: Complex nested serde struct (JSON fallback)");
    let complex_payload = ComplexPayload {
        metadata: PayloadMetadata {
            version: "1.0.0".to_string(),
            source: "quyc_example".to_string(),
            encoding: "utf-8".to_string(),
        },
        content: vec![
            ContentItem {
                id: 1,
                name: "Item 1".to_string(),
                active: true,
            },
            ContentItem {
                id: 2,
                name: "Item 2".to_string(),
                active: false,
            },
            ContentItem {
                id: 3,
                name: "Item 3".to_string(),
                active: true,
            },
        ],
        settings: {
            let mut map = HashMap::new();
            map.insert("timeout".to_string(), "30".to_string());
            map.insert("retries".to_string(), "3".to_string());
            map.insert("debug".to_string(), "true".to_string());
            map
        },
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    let complex_response: JsonResponse = Quyc::json(complex_payload)
        .debug() // Show complex JSON serialization
        .put(&body_url)
        .collect_one();

    println!("   Input: ComplexPayload with nested structs, Vec, HashMap");
    println!("   Content-Type: application/json (automatic JSON serialization)");
    println!("   Response: {:?}\n", complex_response);

    // REAL-WORLD EXAMPLE: File upload simulation
    println!("8️⃣ Real-world example: File upload simulation");
    let file_content = include_bytes!("../Cargo.toml"); // Read actual file as bytes
    let file_response: JsonResponse = Quyc::body(file_content.as_slice())
        .header("x-file-name", "Cargo.toml")
        .header("x-file-type", "toml")
        .debug() // Show file upload headers
        .put(&body_url)
        .collect_one();

    println!(
        "   Input: Cargo.toml file content ({} bytes)",
        file_content.len()
    );
    println!("   Content-Type: application/octet-stream (file data)");
    println!("   Custom Headers: x-file-name, x-file-type");
    println!("   Response: {:?}\n", file_response);

    // REAL-WORLD EXAMPLE: Log data upload
    println!("9️⃣ Real-world example: Log data upload");
    let log_data = format!(
        "[{}] INFO: User login successful\n[{}] DEBUG: Session created\n[{}] INFO: Dashboard loaded\n",
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S")
    );
    let log_response: JsonResponse = Quyc::body(log_data.clone())
        .header("x-log-source", "application")
        .header("x-log-level", "info")
        .debug() // Show log upload
        .put(&body_url)
        .collect_one();

    println!("   Input: Application logs ({} chars)", log_data.len());
    println!("   Content-Type: text/plain (automatic for string data)");
    println!("   Custom Headers: x-log-source, x-log-level");
    println!("   Response: {:?}\n", log_response);

    // LARGE DATA HANDLING: Big binary payload
    println!("🔟 Large data handling: Big binary payload");
    let large_data = vec![42u8; 1024 * 10]; // 10KB of data
    let large_response: JsonResponse = Quyc::body(large_data.clone())
        .debug() // Show large data handling
        .put(&body_url)
        .collect_one();

    println!("   Input: Large Vec<u8> with {} bytes", large_data.len());
    println!("   Content-Type: application/octet-stream (automatic)");
    println!("   Response: {:?}\n", large_response);

    // Cleanup
    server.stop();
    println!("✅ ALL supported body() input types demonstrated!");
    println!("   • &str → text/plain");
    println!("   • String → text/plain");
    println!("   • Bytes → application/octet-stream");
    println!("   • Vec<u8> → application/octet-stream");
    println!("   • &[u8] → application/octet-stream");
    println!("   • T: serde::Serialize + NotSpecializedType → application/json (fallback)");
    println!("   • Real-world file upload and log scenarios");
    Ok(())
}
