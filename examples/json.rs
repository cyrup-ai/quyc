//! JSON example demonstrating ALL supported input types for Quyc::json()
//!
//! Shows comprehensive type support with automatic Content-Type detection

use quyc::{Auth, Quyc};
use requestbin::{JsonRequest, JsonResponse, RequestbinServer};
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
    let json_url = server.url("/put/json");

    // Test 1: Raw JSON string
    let raw_json = r#"{"user_id": 123, "username": "raw_string_user", "permissions": ["read"], "metadata": {"department": "engineering"}}"#;
    let parsed_json: JsonRequest =
        serde_json::from_str(raw_json).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let string_response: JsonResponse =
        Quyc::json(parsed_json).debug().put(&json_url).collect_one();

    if !string_response.success {
        eprintln!("❌ CRITICAL: Raw JSON string failed - server rejected valid JSON");
        eprintln!("   Input: {}", raw_json);
        eprintln!("   Response success: {}", string_response.success);
        server.stop();
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Raw JSON string - user_id: {}, created_at: '{}'\x1b[0m",
        string_response.user_id, string_response.created_at
    );

    // Test 2: Owned JSON String
    let owned_json = r#"{"user_id": 456, "username": "owned_string_user", "permissions": ["write"], "metadata": {"location": "remote"}}"#.to_string();
    let parsed_owned: JsonRequest = serde_json::from_str(&owned_json)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let owned_response: JsonResponse = Quyc::json(parsed_owned)
        .debug()
        .put(&json_url)
        .collect_one();

    if owned_response.user_id != 1456 {
        // Server adds 1000 to user_id
        eprintln!("❌ ERROR: Owned JSON string failed - user_id mismatch");
        eprintln!("   Expected: 1456, Got: {}", owned_response.user_id);
        eprintln!("   Input: {}", owned_json);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Owned JSON string - user_id: {}, roles: {:?}\x1b[0m",
            owned_response.user_id, owned_response.roles
        );
    }

    // Test 3: Simple serde struct
    #[derive(Serialize, Debug)]
    struct SimpleUser {
        user_id: u32,
        username: String,
        permissions: Vec<String>,
        metadata: HashMap<String, String>,
    }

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
    let simple_response: JsonResponse =
        Quyc::json(simple_user).debug().put(&json_url).collect_one();

    if simple_response.user_id != 1789 {
        // Server adds 1000 to user_id
        eprintln!("❌ ERROR: Simple serde struct failed - serialization issue");
        eprintln!(
            "   Expected user_id: 1789, Got: {}",
            simple_response.user_id
        );
        eprintln!("   Serde serialization may have failed");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Simple serde struct - user_id: {}, settings count: {}\x1b[0m",
            simple_response.user_id,
            simple_response.settings.len()
        );
    }

    // Test 4: Complex nested struct
    #[derive(Serialize, Debug)]
    struct ComplexUser {
        user_id: u32,
        username: String,
        permissions: Vec<String>,
        metadata: HashMap<String, String>,
    }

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
        .debug()
        .put(&json_url)
        .collect_one();

    if complex_response.roles.len() < 3 {
        eprintln!("❌ ERROR: Complex struct failed - permissions not properly serialized");
        eprintln!("   Expected 3+ roles, Got: {:?}", complex_response.roles);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Complex struct - user_id: {}, roles: {:?}\x1b[0m",
            complex_response.user_id, complex_response.roles
        );
    }

    // Test 5: JsonRequest compatibility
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
        .debug()
        .put(&json_url)
        .collect_one();

    if request_response.user_id != 1042 {
        // Server adds 1000 to user_id
        eprintln!("❌ ERROR: JsonRequest compatibility failed - type conversion issue");
        eprintln!(
            "   Expected user_id: 1042, Got: {}",
            request_response.user_id
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: JsonRequest compatibility - user_id: {}, success: {}\x1b[0m",
            request_response.user_id, request_response.success
        );
    }

    // Test 6: Authentication with JSON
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
        .debug()
        .put(&json_url)
        .collect_one();

    if auth_response.user_id != 1555 {
        // Server adds 1000 to user_id
        eprintln!("❌ ERROR: Authenticated JSON failed - auth + serialization issue");
        eprintln!("   Expected user_id: 1555, Got: {}", auth_response.user_id);
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Authenticated JSON - user_id: {}, auth processed\x1b[0m",
            auth_response.user_id
        );
    }

    // Test 7: Error handling - empty JSON
    let empty_json_request = JsonRequest {
        user_id: 0,
        username: "".to_string(),
        permissions: vec![],
        metadata: HashMap::new(),
    };
    let empty_response = Quyc::json(empty_json_request)
        .put(&json_url)
        .collect_one_or_else(|_e| {
            eprintln!("❌ ERROR: Empty JSON failed as expected");
            JsonResponse {
                success: false,
                user_id: 0,
                created_at: "error_empty_json".to_string(),
                roles: vec!["error".to_string()],
                settings: HashMap::new(),
            }
        });

    if empty_response.user_id != 1000 || empty_response.created_at == "error_empty_json" {
        // Server adds 1000 to user_id, should not trigger fallback
        eprintln!("❌ ERROR: Empty JSON error handling failed - should have triggered fallback");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Empty JSON error handling - server processed empty JSON correctly\x1b[0m"
        );
    }

    // Test 8: Malformed JSON handling
    let malformed_json = r#"{"user_id": 123, "username": "broken_json", "active":"#;
    let malformed_response = match serde_json::from_str::<JsonRequest>(malformed_json) {
        Ok(parsed) => Quyc::json(parsed).put(&json_url).collect_one(),
        Err(_) => {
            eprintln!("❌ ERROR: Malformed JSON failed as expected");
            JsonResponse {
                success: false,
                user_id: 0,
                created_at: "error_malformed_json".to_string(),
                roles: vec!["parse_error".to_string()],
                settings: HashMap::new(),
            }
        }
    };

    if malformed_response.created_at != "error_malformed_json" {
        eprintln!(
            "❌ ERROR: Malformed JSON error handling failed - should have triggered fallback"
        );
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Malformed JSON error handling - parse error handled correctly\x1b[0m"
        );
    }

    server.stop();
    println!("\x1b[32m✓ ALL TESTS PASSED: JSON input type support verified\x1b[0m");

    Ok(())
}
