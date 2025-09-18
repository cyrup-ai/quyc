//! Comprehensive partitioned download examples
//!
//! Demonstrates various approaches to downloading files with automatic
//! and manual partitioning, progress tracking, and resume capability.

use quyc::{Http3, DownloadConfig};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging to see partition progress
    env_logger::init();
    
    println!("🚀 Partitioned Download Examples\n");
    
    // Example 1: Simple auto-partitioned download (backwards compatible)
    println!("📁 Example 1: Simple Download (auto-partitioning)");
    let simple_progress = Http3::json()
        .download_file("https://httpbin.org/bytes/50000000") // 50MB test file
        .save("/tmp/simple_download.bin")
        .collect_one();
    
    println!("✅ Simple download: {} bytes", simple_progress.bytes_written);
    
    // Example 2: Manual partition configuration
    println!("\n📁 Example 2: Manual Partition Configuration");
    let config = DownloadConfig::new("https://httpbin.org/bytes/100000000") // 100MB
        .partition_count(8)  // Force 8 partitions
        .chunk_size(16384);  // 16KB chunks
    
    let manual_progress = Http3::json()
        .debug() // Enable debug logging to see partition coordination
        .download_file(config)
        .save("/tmp/manual_partitioned.bin")
        .collect_one();
    
    println!("✅ Manual partitioned: {} bytes", manual_progress.bytes_written);
    
    // Example 3: Progress monitoring with streaming
    println!("\n📁 Example 3: Progress Monitoring");
    let config = DownloadConfig::new("https://httpbin.org/bytes/200000000") // 200MB
        .partition_count(16); // Aggressive partitioning
    
    let progress_stream = Http3::json()
        .download_file(config)
        .save("/tmp/monitored_download.bin");
    
    for progress in progress_stream {
        if let Some(percentage) = progress.progress_percentage() {
            print!("\r📊 Progress: {:.1}% ({} bytes)    ", 
                   percentage, progress.bytes_written);
            std::io::Write::flush(&mut std::io::stdout())?;
        }
        
        if progress.is_finished() {
            println!("\n✅ Download complete!");
            break;
        }
    }
    
    // Example 4: Resume interrupted download
    println!("\n📁 Example 4: Resume Capability");
    let resume_config = DownloadConfig::new("https://httpbin.org/bytes/150000000")
        .partition_count(6)
        .resume(true); // Enable resume (default)
    
    // First attempt (simulate interruption by only reading first chunk)
    let resume_stream = Http3::json()
        .download_file(resume_config.clone())
        .save("/tmp/resumable_download.bin");
    
    for (i, progress) in resume_stream.enumerate() {
        if i == 0 {
            println!("🔄 Started download, simulating interruption...");
            break; // Simulate interruption
        }
    }
    
    // Resume the download
    println!("🔄 Resuming interrupted download...");
    let resumed_progress = Http3::json()
        .download_file(resume_config)
        .save("/tmp/resumable_download.bin")
        .collect_one();
    
    println!("✅ Resumed download: {} bytes", resumed_progress.bytes_written);
    
    // Example 5: Error handling and fallbacks
    println!("\n📁 Example 5: Error Handling");
    let error_config = DownloadConfig::new("https://invalid-domain-12345.com/file.zip");
    
    let error_progress = Http3::json()
        .timeout_seconds(5)
        .retry_attempts(2)
        .download_file(error_config)
        .save("/tmp/error_download.bin")
        .collect_one();
    
    if let Some(error) = error_progress.error() {
        println!("❌ Expected error: {}", error);
    }
    
    println!("\n🎯 All partitioned download examples completed!");
    Ok(())
}