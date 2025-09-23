use quyc::{Quyc};
use requestbin::{RequestbinServer, SerdeResponseType};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init()?;
    
    // Start requestbin server
    let server = RequestbinServer::start().await?;
    println!("✨ Test server running on {}", server.base_url());
    
    let json_url = server.url("/json");
    
    // Test with raw bytes first
    println!("🔍 Testing raw response...");
    
    let response_stream = Quyc::debug()
        .get::<Vec<u8>>(&json_url);
        
    // Collect raw bytes
    let mut all_bytes = Vec::new();
    // This is a simplified version - in real code we'd use proper stream iteration
    
    println!("Raw response would be processed here...");
    
    // Now test with SerdeResponseType
    println!("🔍 Testing SerdeResponseType deserialization...");
    let typed_response: SerdeResponseType = Quyc::debug()
        .get(&json_url)
        .collect_one();
        
    println!("Response: {:?}", typed_response);
    
    server.stop();
    Ok(())
}