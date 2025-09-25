use quyc::Quyc;

// Initialize crypto provider for tests
fn init_crypto_provider() {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

#[tokio::test]
async fn debug_head_response() {
    init_crypto_provider();
    
    println!("🔍 Testing HEAD request debug");
    
    // Test with a simple HTTP endpoint
    let response = Quyc::head("http://httpbin.org/get");
    
    println!("Response status: {}", response.status());
    println!("Response status_code: {:?}", response.status_code());
    println!("Response headers count: {}", response.headers().len());
    println!("Response is_success: {}", response.is_success());
    println!("Response is_error: {}", response.is_error());
    println!("Response is_redirect: {}", response.is_redirect());
    
    // Print first few headers
    let headers = response.headers();
    println!("Headers:");
    for (i, header) in headers.iter().enumerate().take(5) {
        if let Ok(value_str) = header.value.to_str() {
            println!("  {}: {}", header.name, value_str);
        }
        if i >= 4 { break; }
    }
    
    if response.status() == 0 {
        println!("❌ No status received - request may have failed");
    } else {
        println!("✅ Got status: {}", response.status());
    }
}