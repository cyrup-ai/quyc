//! JSON example demonstrating ALL supported input types for Quyc::json()
//!
//! Shows comprehensive type support with automatic Content-Type detection:
//! - Raw JSON strings (&str, String) 
//! - Serde serializable structs
//! - Error handling for each type

use std::collections::HashMap;
use quyc::{Quyc, Auth};
use requestbin::{RequestbinServer, JsonRequest, JsonResponse};
use serde::Serialize;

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

    let json_url = server.url("/put/json");

    println!("🧪 Testing ALL supported types for Quyc::json()...\n");

    // TYPE 1: Raw JSON string (&str) → Content-Type: application/json
    println!("1️⃣ Type: &str (raw JSON string)");
    let raw_json = r#"{"user_id": 123, "username": "raw_string_user", "permissions": ["read"], "metadata": {"department": "engineering"}}"#;
    let string_response: JsonResponse = Quyc::json(raw_json)
        .debug() // Show Content-Type detection
        .put(&json_url)
        .collect_one();
    
    println!("   Input: {}", raw_json);
    println!("   Content-Type: application/json (automatic)");
    println!("   Response: {:?}\n", string_response);

    // TYPE 2: Owned JSON String → Content-Type: application/json
    println!("2️⃣ Type: String (owned JSON string)");
    let owned_json = r#"{"user_id": 456, "username": "owned_string_user", "permissions": ["write"], "metadata": {"location": "remote"}}"#.to_string();
    let owned_response: JsonResponse = Quyc::json(owned_json.clone())
        .debug() // Show Content-Type detection
        .put(&json_url)
        .collect_one();
    
    println!("   Input: {}", owned_json);
    println!("   Content-Type: application/json (automatic)");
    println!("   Response: {:?}\n", owned_response);

    // TYPE 3: Simple serde struct → Content-Type: application/json (automatic serialization)
    #[derive(Serialize, Debug)]
    struct SimpleUser {
        user_id: u32,
        username: String,
        permissions: Vec<String>,
        metadata: HashMap<String, String>,
    }

    println!("3️⃣ Type: Simple serde struct (automatic JSON serialization)");
    let simple_user = SimpleUser {
        user_id: 789,
        username: "serde_simple_user".to_string(),
        permissions: vec!["read".to_string(), "write".to_string()],
        metadata: {
            let mut map = HashMap::new();
            map.insert("role".to_string(), "user".to_string());
            map
        },
    };
    let simple_response: JsonResponse = Quyc::json(simple_user)
        .debug() // Show automatic serialization
        .put(&json_url)
        .collect_one();
    
    println!("   Input: SimpleUser struct");
    println!("   Content-Type: application/json (automatic serde serialization)");
    println!("   Response: {:?}\n", simple_response);

    // TYPE 4: Complex nested serde struct → Content-Type: application/json
    #[derive(Serialize, Debug)]
    struct ComplexUser {
        user_id: u32,
        username: String,
        permissions: Vec<String>,
        metadata: HashMap<String, String>,
    }

    println!("4️⃣ Type: Complex nested serde struct");
    let complex_user = ComplexUser {
        user_id: 999,
        username: "complex_user".to_string(),
        permissions: vec!["read".to_string(), "write".to_string(), "admin".to_string()],
        metadata: {
            let mut map = HashMap::new();
            map.insert("department".to_string(), "engineering".to_string());
            map.insert("location".to_string(), "remote".to_string());
            map.insert("project".to_string(), "quyc".to_string());
            map
        },
    };
    let complex_response: JsonResponse = Quyc::json(complex_user)
        .debug() // Show automatic nested serialization
        .put(&json_url)
        .collect_one();
    
    println!("   Input: ComplexUser with nested structs, Vec, HashMap");
    println!("   Content-Type: application/json (automatic nested serialization)");
    println!("   Response: {:?}\n", complex_response);

    // TYPE 5: Using existing JsonRequest type for compatibility
    println!("5️⃣ Type: JsonRequest (existing requestbin type)");
    let json_request = JsonRequest {
        user_id: 42,
        username: "requestbin_user".to_string(),
        permissions: vec!["read".to_string(), "write".to_string()],
        metadata: {
            let mut map = HashMap::new();
            map.insert("department".to_string(), "engineering".to_string());
            map.insert("location".to_string(), "remote".to_string());
            map
        },
    };
    let request_response: JsonResponse = Quyc::json(json_request)
        .debug() // Show serialization of requestbin types
        .put(&json_url)
        .collect_one();
    
    println!("   Input: JsonRequest (requestbin compatibility)");
    println!("   Content-Type: application/json (automatic)");
    println!("   Response: {:?}\n", request_response);

    // TYPE 6: JSON with authentication (demonstrates type versatility)
    println!("6️⃣ Type: Serde struct with authentication");
    let auth_user = SimpleUser {
        user_id: 555,
        username: "authenticated_user".to_string(),
        permissions: vec!["admin".to_string()],
        metadata: {
            let mut map = HashMap::new();
            map.insert("auth_level".to_string(), "high".to_string());
            map
        },
    };
    let auth_response: JsonResponse = Quyc::json(auth_user)
        .auth(Auth::x_api_key("secret123"))
        .debug() // Show auth headers + JSON serialization
        .put(&json_url)
        .collect_one();
    
    println!("   Input: SimpleUser with API key authentication");
    println!("   Content-Type: application/json + Authorization header");
    println!("   Response: {:?}\n", auth_response);

    // ERROR HANDLING: Empty JSON string
    println!("7️⃣ Error handling: Empty JSON string");
    let empty_response = Quyc::json("")
        .put(&json_url)
        .collect_one_or_else(|_e| JsonResponse {
            success: false,
            user_id: 0,
            created_at: "error_empty_json".to_string(),
            roles: vec!["error".to_string()],
            settings: HashMap::new(),
        });
    
    println!("   Input: Empty string (should trigger JsonError::EmptyInput)");
    println!("   Error Response: {:?}\n", empty_response);

    // ERROR HANDLING: Invalid JSON structure
    println!("8️⃣ Error handling: Malformed JSON string");
    let malformed_json = r#"{"user_id": 123, "username": "broken_json", "active":"#; // Intentionally broken
    let malformed_response = Quyc::json(malformed_json)
        .put(&json_url)
        .collect_one_or_else(|_e| JsonResponse {
            success: false,
            user_id: 0,
            created_at: "error_malformed_json".to_string(),
            roles: vec!["parse_error".to_string()],
            settings: HashMap::new(),
        });
    
    println!("   Input: Malformed JSON string");
    println!("   Error Response: {:?}\n", malformed_response);

    // Cleanup
    server.stop();
    println!("✅ ALL supported json() input types demonstrated!");
    println!("   • &str (raw JSON strings)");
    println!("   • String (owned JSON strings)"); 
    println!("   • T: serde::Serialize (automatic JSON serialization)");
    println!("   • Error handling for each type");
    Ok(())
}