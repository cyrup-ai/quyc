use tokio::net::TcpStream;
use std::time::Duration;

#[tokio::main]
async fn main() {
    println!("Testing TCP connection to api.together.xyz:443");
    
    match tokio::time::timeout(
        Duration::from_secs(10),
        TcpStream::connect("api.together.xyz:443")
    ).await {
        Ok(Ok(stream)) => {
            println!("✅ TCP connection successful!");
            println!("Local addr: {:?}", stream.local_addr());
            println!("Peer addr: {:?}", stream.peer_addr());
        }
        Ok(Err(e)) => {
            println!("❌ TCP connection failed: {}", e);
        }
        Err(_) => {
            println!("❌ TCP connection timed out after 10 seconds");
        }
    }
}