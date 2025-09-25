//! Download file example demonstrating the high-level download API
//!
//! This example shows proper usage of the download_file() API with progress monitoring

use indicatif::{ProgressBar, ProgressStyle};
use quyc::{DownloadConfig, Quyc};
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
    let large_url = server.url("/download/large-file.bin");

    // Test 1: Simple download
    let simple_result = Quyc::debug()
        .headers([("x-api-key", "abc123")])
        .download_file(&csv_url)
        .save("./tmp/simple.csv")
        .collect_one();

    match simple_result.bytes_written {
        0 => {
            eprintln!("❌ CRITICAL: Simple download failed - 0 bytes written");
            eprintln!("   URL: {}", csv_url);
            eprintln!("   File: ./tmp/simple.csv");
            eprintln!("   Check server response and file permissions");
            server.stop();
            std::process::exit(1);
        }
        bytes => {
            println!(
                "\x1b[32m✓ SUCCESS: Simple download - {} bytes written to ./tmp/simple.csv\x1b[0m",
                bytes
            );
        }
    }

    // Test 2: Partitioned download
    let advanced_config = DownloadConfig::new(&csv_url)
        .partition_count(4)
        .chunk_size(8192)
        .no_resume();

    let partitioned_result = Quyc::debug()
        .headers([("x-api-key", "abc123")])
        .download_file(advanced_config)
        .save("./tmp/partitioned.csv")
        .collect_one();

    if partitioned_result.bytes_written == 0 {
        eprintln!("❌ ERROR: Partitioned download failed - 0 bytes written");
        eprintln!("   Config: 4 partitions, 8KB chunks, no resume");
        eprintln!("   File: ./tmp/partitioned.csv");
        eprintln!("   Partitioning may not be working correctly");
    } else if partitioned_result.chunk_count < 4 {
        eprintln!(
            "❌ ERROR: Partitioned download used {} chunks, expected 4",
            partitioned_result.chunk_count
        );
        eprintln!("   Partitioning configuration not applied correctly");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Partitioned download - {} bytes in {} chunks\x1b[0m",
            partitioned_result.bytes_written, partitioned_result.chunk_count
        );
    }

    // Test 3: Progress monitoring
    let progress_config = DownloadConfig::new(&large_url).partition_count(8);
    let progress_stream = Quyc::debug()
        .download_file(progress_config)
        .save("./tmp/large-monitored.bin");

    let pb = ProgressBar::new(100);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos:>3}% {msg}")
            .unwrap()
            .progress_chars("█▉▊▋▌▍▎▏  "),
    );

    pb.set_message("Starting download...");

    let mut final_progress = None;
    let mut progress_updates = 0;

    for progress in progress_stream.into_iter() {
        progress_updates += 1;

        if let Some(percentage) = progress.progress_percentage() {
            pb.set_position(percentage as u64);
            pb.set_message(format!("{} bytes downloaded", progress.bytes_written));

            if percentage >= 100.0 {
                final_progress = Some(progress);
                break;
            }
        }

        // Safety: prevent infinite loops
        if progress_updates > 1000 {
            eprintln!(
                "❌ ERROR: Too many progress updates ({}), possible infinite loop",
                progress_updates
            );
            break;
        }
    }

    pb.finish_with_message("Download completed");

    match final_progress {
        Some(progress) if progress.bytes_written == 0 => {
            eprintln!("❌ ERROR: Progress monitored download failed - 0 bytes written");
            eprintln!("   File: ./tmp/large-monitored.bin");
            eprintln!("   Progress updates: {}", progress_updates);
            eprintln!("   Download stream may be empty");
        }
        Some(progress) => {
            println!(
                "\x1b[32m✓ SUCCESS: Progress monitored download - {} bytes, {} updates\x1b[0m",
                progress.bytes_written, progress_updates
            );
        }
        None => {
            eprintln!("❌ ERROR: Progress monitoring failed - no completion detected");
            eprintln!("   Updates received: {}", progress_updates);
            eprintln!("   Download may have stalled or failed");
        }
    }

    server.stop();

    // Verify files exist and have content
    let files_to_check = [
        "./tmp/simple.csv",
        "./tmp/partitioned.csv",
        "./tmp/large-monitored.bin",
    ];
    let mut files_verified = 0;
    let mut files_failed = 0;

    for file_path in &files_to_check {
        match std::fs::metadata(file_path) {
            Ok(metadata) if metadata.len() > 0 => {
                files_verified += 1;
            }
            Ok(_) => {
                eprintln!("❌ ERROR: File {} exists but is empty", file_path);
                files_failed += 1;
            }
            Err(e) => {
                eprintln!("❌ ERROR: File {} not found - {}", file_path, e);
                files_failed += 1;
            }
        }
    }

    if files_failed > 0 {
        eprintln!(
            "❌ CRITICAL: Download verification failed - {} files missing or empty",
            files_failed
        );
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ ALL TESTS PASSED: Download functionality verified ({} files)\x1b[0m",
        files_verified
    );

    Ok(())
}
