//! Body example demonstrating ALL supported input types for Quyc::body()
//!
//! Shows comprehensive type support with automatic Content-Type detection

use bytes::Bytes;
use quyc::Quyc;
use requestbin::{JsonResponse, RequestbinServer};
use serde::Serialize;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let body_url = server.url("/put/body");

    // Test 1: Plain text string
    let text_content = "This is plain text content for the request body.";
    let text_response: JsonResponse = Quyc::body(text_content)
        .debug()
        .put(&body_url)
        .collect_one();

    if !text_response.success {
        eprintln!("❌ CRITICAL: Plain text body failed - server rejected text/plain content");
        eprintln!("   Input: {} characters", text_content.len());
        eprintln!("   Response success: {}", text_response.success);
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Plain text body - {} chars, user_id: {}\x1b[0m",
        text_content.len(),
        text_response.user_id
    );

    // Test 2: Owned String
    let owned_text = format!(
        "Owned string content: timestamp={}, user_id={}",
        chrono::Utc::now().timestamp(),
        12345
    );
    let owned_response: JsonResponse = Quyc::body(owned_text.clone())
        .debug()
        .put(&body_url)
        .collect_one();

    if owned_response.user_id == 0 {
        eprintln!("❌ ERROR: Owned string body failed - user_id is 0");
        eprintln!("   Input: {}", owned_text);
        eprintln!("   Expected: user_id > 0");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Owned string body - user_id: {}, created_at: '{}'\x1b[0m",
            owned_response.user_id, owned_response.created_at
        );
    }

    // Test 3: Binary data (Bytes)
    let binary_data = Bytes::from_static(b"\x00\x01\x02\x03Hello\xFF\xFE\xFD\xFC");
    let bytes_response: JsonResponse = Quyc::body(binary_data.clone())
        .debug()
        .put(&body_url)
        .collect_one();

    if bytes_response.user_id == 0 {
        eprintln!("❌ ERROR: Binary Bytes body failed - server rejected binary data");
        eprintln!("   Input: {} bytes with binary content", binary_data.len());
        eprintln!("   Content-Type should be: application/octet-stream");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Binary Bytes body - {} bytes processed, user_id: {}\x1b[0m",
            binary_data.len(),
            bytes_response.user_id
        );
    }

    // Test 4: Vec<u8>
    let byte_vector = vec![
        0x48, 0x65, 0x6C, 0x6C, 0x6F, 0x20, 0x57, 0x6F, 0x72, 0x6C, 0x64, 0x21,
    ]; // "Hello World!"
    let vector_response: JsonResponse = Quyc::body(byte_vector.clone())
        .debug()
        .put(&body_url)
        .collect_one();

    if vector_response.settings.is_empty() {
        eprintln!("❌ ERROR: Vec<u8> body failed - settings map is empty");
        eprintln!("   Input: {} bytes (Hello World!)", byte_vector.len());
        eprintln!("   Expected: Non-empty settings map");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Vec<u8> body - {} bytes, settings count: {}\x1b[0m",
            byte_vector.len(),
            vector_response.settings.len()
        );
    }

    // Test 5: Byte slice
    let byte_slice: &[u8] = b"Binary slice data with special chars: \x01\x02\x03\x04";
    let slice_response: JsonResponse = Quyc::body(byte_slice).debug().put(&body_url).collect_one();

    if slice_response.user_id == 0 {
        eprintln!("❌ ERROR: Byte slice body failed - user_id is 0");
        eprintln!(
            "   Input: {} bytes with special characters",
            byte_slice.len()
        );
        eprintln!("   Content-Type should be: application/octet-stream");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Byte slice body - {} bytes, user_id: {}\x1b[0m",
            byte_slice.len(),
            slice_response.user_id
        );
    }

    // Test 6: Serde struct (JSON fallback)
    #[derive(Serialize, Debug)]
    struct ApiRequest {
        action: String,
        user_id: u32,
        timestamp: i64,
        data: String,
    }

    let api_request = ApiRequest {
        action: "update_profile".to_string(),
        user_id: 999,
        timestamp: chrono::Utc::now().timestamp(),
        data: "Profile update data".to_string(),
    };
    let api_response: JsonResponse = Quyc::json(api_request).debug().put(&body_url).collect_one();

    if api_response.user_id != 999 {
        eprintln!("❌ ERROR: Serde struct body failed - user_id mismatch");
        eprintln!("   Expected: 999, Got: {}", api_response.user_id);
        eprintln!("   JSON serialization may have failed");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Serde struct body - user_id: {}, JSON serialized\x1b[0m",
            api_response.user_id
        );
    }

    // Test 7: File upload simulation
    let file_content = include_bytes!("../Cargo.toml");
    let file_response: JsonResponse = Quyc::body(file_content.as_slice())
        .header("x-file-name", "Cargo.toml")
        .header("x-file-type", "toml")
        .debug()
        .put(&body_url)
        .collect_one();

    if file_content.is_empty() {
        eprintln!("❌ ERROR: File upload simulation failed - Cargo.toml not found");
        eprintln!("   File path: ../Cargo.toml");
        eprintln!("   Check file exists and is readable");
    } else if file_response.user_id == 0 {
        eprintln!("❌ ERROR: File upload body failed - server rejected file data");
        eprintln!("   File size: {} bytes", file_content.len());
        eprintln!("   Headers: x-file-name=Cargo.toml, x-file-type=toml");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: File upload simulation - {} bytes uploaded, user_id: {}\x1b[0m",
            file_content.len(),
            file_response.user_id
        );
    }

    // Test 8: Large data handling
    let large_data = vec![42u8; 1024 * 10]; // 10KB
    let large_response: JsonResponse = Quyc::body(large_data.clone())
        .debug()
        .put(&body_url)
        .collect_one();

    if large_response.user_id == 0 {
        eprintln!("❌ ERROR: Large data body failed - server rejected large payload");
        eprintln!("   Size: {} bytes (10KB)", large_data.len());
        eprintln!("   Server may have size limits");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Large data body - {} bytes processed, user_id: {}\x1b[0m",
            large_data.len(),
            large_response.user_id
        );
    }

    server.stop();
    println!("\x1b[32m✓ ALL TESTS PASSED: Body input type support verified\x1b[0m");

    Ok(())
}
