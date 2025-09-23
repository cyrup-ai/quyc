use quyc::Quyc;
use requestbin::RequestbinServer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize support utilities
    examples_support::init_example();

    // Start requestbin server for testing
    let server = RequestbinServer::start().await?;
    println!("✨ Test server running on {}", server.base_url());

    let csv_url = server.url("/download/file.csv");

    println!("🔍 Testing partitioned download debug...");

    // Test partitioned download with debug
    let result = Quyc::debug()
        .download_file(&csv_url)
        .partitions(2)
        .save("./tmp/debug_partitioned.csv")
        .collect();

    println!("📊 Partitioned result: {result:?}");

    Ok(())
}
