//! Download file example demonstrating the high-level download API
//!
//! This example shows proper usage of the download_file() API with:
//! - Simple .save() and .collect() pattern (no manual stream processing!)
//! - Progress monitoring with indicatif
//! - Partitioned downloads with configuration
//! - Proper error handling

use indicatif::{ProgressBar, ProgressStyle};
use quyc::{Quyc, DownloadConfig};
use requestbin::RequestbinServer;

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

    let csv_url = server.url("/download/file.csv");
    let large_url = server.url("/download/large-file.bin");

    println!("📊 Testing download_file with HIGH-LEVEL API patterns...\n");

    // 1. Simple download using .save() and .collect() - the correct pattern!
    println!("1️⃣ Simple download with .save() and .collect():");
    let simple_result = Quyc::debug()
        .headers([("x-api-key", "abc123")])
        .download_file(&csv_url) // High-level API call
        .save("./tmp/simple.csv")
        .collect_one(); // Simple collection, no manual stream processing!
    
    println!("   Result: {:?}\n", simple_result);

    // 2. Advanced partitioned download with configuration
    println!("2️⃣ Partitioned download with custom config:");
    let advanced_config = DownloadConfig::new(&csv_url)
        .partition_count(4)    // Force 4 partitions even for small file
        .chunk_size(8192)      // 8KB chunks
        .no_resume();          // Disable resume for testing

    let partitioned_result = Quyc::debug()
        .headers([("x-api-key", "abc123")])
        .download_file(advanced_config) // Pass config directly
        .save("./tmp/partitioned.csv")
        .collect_one(); // Again, simple high-level collection!
    
    println!("   Result: {:?}\n", partitioned_result);

    // 3. Progress monitoring example using the streaming API correctly
    println!("3️⃣ Progress monitoring with proper streaming:");
    let progress_config = DownloadConfig::new(&large_url)
        .partition_count(8);

    let progress_stream = Quyc::debug()
        .download_file(progress_config)
        .save("./tmp/large-monitored.bin");

    // Setup progress bar
    let pb = ProgressBar::new(100);
    pb.set_style(ProgressStyle::default_bar()
        .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos:>3}% {msg}")
        .unwrap()
        .progress_chars("█▉▊▋▌▍▎▏  "));

    pb.set_message("Starting download...");

    // Iterate through progress updates - this is the correct way!
    for progress in progress_stream.into_iter() {
        if let Some(percentage) = progress.progress_percentage() {
            pb.set_position(percentage as u64);
            pb.set_message(format!("{} bytes downloaded", progress.bytes_written));
            
            if percentage >= 100.0 {
                break;
            }
        }
    }

    pb.finish_with_message("✅ Download completed!");

    // Cleanup
    server.stop();
    println!("\n✅ All download patterns demonstrated using HIGH-LEVEL API!");
    Ok(())
}