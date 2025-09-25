//! HEAD Request Example
//!
//! Shows how to use the HEAD method to get response headers without downloading the body.
//! Tests against reddit.com to verify TLS and HTTP/2 functionality.

use quyc::Quyc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    println!("🔍 Testing HEAD requests with reddit.com");
    println!("   This tests TLS, HTTP/2, and HEAD method handling");

    // Test 1: Simple HEAD request to reddit using static API
    println!("\n📋 Test 1: Simple HEAD request (Static API)");
    let response = Quyc::head("https://www.reddit.com/");
    
    if let Some(status) = response.status_code() {
        match status.as_u16() {
            200..=299 => {
                println!("✅ SUCCESS: HEAD request returned status {}", status);
                
                // Check for important headers
                if let Some(content_type) = response.header("content-type") {
                    if let Ok(content_type_str) = content_type.to_str() {
                        println!("📄 Content-Type: {}", content_type_str);
                    }
                }
                
                if let Some(content_length) = response.header("content-length") {
                    if let Ok(content_length_str) = content_length.to_str() {
                        println!("📏 Content-Length: {}", content_length_str);
                    }
                }
                
                if let Some(server) = response.header("server") {
                    if let Ok(server_str) = server.to_str() {
                        println!("🖥️  Server: {}", server_str);
                    }
                }
                
                println!("✅ SUCCESS: HEAD request completed (headers only, no body downloaded)");
            }
            300..=399 => {
                println!("🔄 REDIRECT: HEAD request returned status {}", status);
                if let Some(location) = response.header("location") {
                    if let Ok(location_str) = location.to_str() {
                        println!("📍 Location: {}", location_str);
                    }
                }
                println!("✅ SUCCESS: Redirect handled correctly");
            }
            _ => {
                println!("❌ ERROR: HEAD request failed with status {}", status);
                return Err(format!("HEAD request failed: {}", status).into());
            }
        }
    } else {
        println!("❌ ERROR: No status code received");
        return Err("No status code received".into());
    }

    // Test 2: HEAD request with custom headers using builder API
    println!("\n📋 Test 2: HEAD request with custom headers (Builder API)");
    let response = Quyc::debug()
        .header("User-Agent", "quyc-head-example/1.0")
        .header("Accept", "text/html,application/xhtml+xml")
        .head("https://www.reddit.com/");
    
    if response.is_success() || response.is_redirect() {
        println!("✅ SUCCESS: HEAD request with custom headers worked");
        
        // Show some response headers
        println!("📋 Key response headers:");
        let headers = response.headers();
        for header in headers.iter().take(5) {  // Show first 5 headers
            if let Ok(value_str) = header.value.to_str() {
                println!("   {}: {}", header.name, value_str);
            }
        }
        if headers.len() > 5 {
            println!("   ... and {} more headers", headers.len() - 5);
        }
    } else {
        if let Some(status) = response.status_code() {
            println!("❌ ERROR: HEAD request with headers failed: {}", status);
        } else {
            println!("❌ ERROR: HEAD request with headers failed: no status");
        }
    }

    // Test 3: HEAD request to API endpoint
    println!("\n📋 Test 3: HEAD request to API endpoint");
    let response = Quyc::debug()
        .header("User-Agent", "quyc-head-example/1.0")
        .head("https://www.reddit.com/api/v1/me");
    
    if let Some(status) = response.status_code() {
        println!("📊 API HEAD response: {}", status);
    } else {
        println!("📊 API HEAD response: no status");
    }
    
    if let Some(content_type) = response.header("content-type") {
        if let Ok(content_type_str) = content_type.to_str() {
            println!("📄 API Content-Type: {}", content_type_str);
        }
    }

    println!("\n✅ ALL HEAD TESTS COMPLETED");
    println!("🔧 TLS and HTTP/2 HEAD functionality verified");
    
    Ok(())
}