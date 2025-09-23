use quyc::{Quyc};
use requestbin::{RequestbinServer};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug, Default)]
struct SimpleResponse {
    pub message: String,
    pub number: i32,
}

impl ystream::prelude::MessageChunk for SimpleResponse {
    fn bad_chunk(error: String) -> Self {
        println!("🚨 BadChunk created with error: {}", error);
        Self {
            message: format!("BAD_CHUNK: {}", error),
            number: -1,
        }
    }
    
    fn error(&self) -> Option<&str> {
        if self.message.starts_with("BAD_CHUNK") {
            Some(&self.message)
        } else {
            None
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main()).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();
    
    let server = RequestbinServer::start().await?;
    println!("✨ Test server running on {}", server.base_url());
    
    let json_url = server.url("/json");
    
    println!("🔍 Testing with SimpleResponse...");
    let simple_response: SimpleResponse = Quyc::debug()
        .get(&json_url)
        .collect_one();
        
    println!("SimpleResponse: {:?}", simple_response);
    
    server.stop();
    Ok(())
}