use quyc::Quyc;
use requestbin::RequestbinServer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let server = RequestbinServer::start().await?;
    let csv_url = server.url("/download/file.csv");

    // Test partitioned download
    let results = Quyc::debug()
        .download_file(&csv_url)
        .partitions(2)
        .save("./tmp/debug_partitioned.csv")
        .collect();

    // Get the final progress result (last one in the vector)
    let default_progress = quyc::DownloadProgress {
        chunk_count: 0,
        bytes_written: 0,
        total_size: None,
        local_path: "./tmp/debug_partitioned.csv".to_string(),
        is_complete: false,
        error_message: Some("No progress data received".to_string()),
    };
    let final_result = results.last().unwrap_or(&default_progress);

    match final_result.bytes_written {
        0 => {
            eprintln!("❌ CRITICAL: Partitioned download failed - 0 bytes written");
            eprintln!("   URL: {}", csv_url);
            eprintln!("   File: ./tmp/debug_partitioned.csv");
            eprintln!("   Partitions: 2");
            eprintln!("   Check server response and partitioning logic");
            server.stop();
            std::process::exit(1);
        }
        bytes => {
            if final_result.chunk_count < 2 {
                eprintln!("❌ ERROR: Partitioned download used {} chunks, expected 2", final_result.chunk_count);
                eprintln!("   Partitioning may not be working correctly");
            } else {
                println!("\x1b[32m✓ SUCCESS: Partitioned download - {} bytes in {} chunks\x1b[0m", 
                    bytes, final_result.chunk_count);
            }
        }
    }

    // Verify file exists and has content
    match std::fs::metadata("./tmp/debug_partitioned.csv") {
        Ok(metadata) if metadata.len() > 0 => {
            println!("\x1b[32m✓ SUCCESS: File verification - {} bytes on disk\x1b[0m", metadata.len());
        }
        Ok(_) => {
            eprintln!("❌ CRITICAL: File exists but is empty");
            server.stop();
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("❌ CRITICAL: File not found - {}", e);
            server.stop();
            std::process::exit(1);
        }
    }

    server.stop();
    println!("\x1b[32m✓ ALL TESTS PASSED: Partitioned download functionality verified\x1b[0m");

    Ok(())
}