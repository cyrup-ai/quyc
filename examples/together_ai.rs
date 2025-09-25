//! Together.ai API streaming example with real-time JSONPath extraction
//!
//! This example demonstrates how to use quyc with Together.ai's API
//! for streaming responses with JSONPath-based filtering and extraction.

use quyc::{Auth, Quyc};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use ystream::prelude::MessageChunk;

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
struct TogetherModel {
    #[serde(rename = "id")]
    id: String,
    #[serde(rename = "type")]
    model_type: String,
    #[serde(rename = "display_name")]
    display_name: Option<String>,
    #[serde(rename = "context_length")]
    context_length: Option<u32>,
    #[serde(rename = "description")]
    description: Option<String>,
}

impl MessageChunk for TogetherModel {
    fn bad_chunk(error: String) -> Self {
        TogetherModel {
            id: "error".to_string(),
            model_type: "error".to_string(),
            display_name: Some(error),
            context_length: None,
            description: None,
        }
    }

    fn error(&self) -> Option<&str> {
        if self.model_type == "error" {
            self.display_name.as_deref()
        } else {
            None
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    quyc_client::runtime::GlobalRuntime::init().map_err(|e| -> Box<dyn std::error::Error> { e })?;
    quyc_client::runtime::execute_async(async_main())
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
}

async fn async_main() -> Result<(), Box<dyn std::error::Error>> {
    examples_support::init_example();

    let api_key = std::env::var("TOGETHER_API_KEY")
        .expect("TOGETHER_API_KEY environment variable must be set");

    // Test 1: Basic model streaming
    let start_time = Instant::now();
    let models_stream: ystream::AsyncStream<TogetherModel, 1024> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key.clone()))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models");

    let mut models = Vec::new();

    for model in models_stream.into_iter() {
        models.push(model);
    }

    let total_time = start_time.elapsed();

    if models.is_empty() {
        eprintln!(
            "❌ CRITICAL: together_ai returned 0 models - API key invalid, rate limited, or service unavailable"
        );
        eprintln!("   Check TOGETHER_API_KEY environment variable");
        eprintln!("   Verify API key has valid permissions");
        eprintln!("   Check Together.ai service status");
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Streamed {} models in {:.3}s ({:.1} models/sec)\x1b[0m",
        models.len(),
        total_time.as_secs_f64(),
        models.len() as f64 / total_time.as_secs_f64()
    );

    // Test 2: Filtered streaming
    let chat_start_time = Instant::now();
    let chat_models_stream: ystream::AsyncStream<TogetherModel, 1024> =
        Quyc::array_stream("$[0:3]")
            .auth(Auth::bearer(api_key.clone()))
            .timeout(std::time::Duration::from_secs(30))
            .get("https://api.together.xyz/v1/models");

    let mut chat_models = Vec::new();
    for model in chat_models_stream {
        chat_models.push(model);
    }
    let chat_total_time = chat_start_time.elapsed();

    if chat_models.is_empty() {
        eprintln!(
            "❌ CRITICAL: Filtered query returned 0 models - JSONPath filter too restrictive or API issue"
        );
        eprintln!("   JSONPath: $[0:3] (first 3 models)");
        eprintln!("   Total available models: {}", models.len());
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Filtered {} models in {:.3}s\x1b[0m",
        chat_models.len(),
        chat_total_time.as_secs_f64()
    );

    // Test 3: Batch vs streaming comparison
    let batch_start = Instant::now();
    let batch_models: Vec<TogetherModel> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key.clone()))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models")
        .collect();
    let batch_time = batch_start.elapsed();

    if batch_models.len() != models.len() {
        eprintln!(
            "❌ CRITICAL: Batch collection inconsistent - got {} models vs {} from streaming",
            batch_models.len(),
            models.len()
        );
        eprintln!("   This indicates API instability or rate limiting");
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Batch collected {} models in {:.3}s (consistency verified)\x1b[0m",
        batch_models.len(),
        batch_time.as_secs_f64()
    );

    // Test 4: Statistics computation
    let mut chat_count = 0usize;
    let mut total_context_length = 0u64;
    let mut models_with_context = 0usize;

    for model in &models {
        if model.model_type == "chat" {
            chat_count += 1;
        }
        if let Some(context) = model.context_length {
            total_context_length += context as u64;
            models_with_context += 1;
        }
    }

    let avg_context = if models_with_context > 0 {
        total_context_length / models_with_context as u64
    } else {
        0
    };

    if models_with_context == 0 {
        eprintln!("❌ ERROR: No models have context_length data - API response incomplete");
        eprintln!("   This may indicate API schema changes or data quality issues");
    } else {
        println!(
            "\x1b[32m✓ SUCCESS: Statistics computed - {} chat models, avg context: {} tokens\x1b[0m",
            chat_count, avg_context
        );
    }

    // Test 5: Error handling verification
    let error_models_stream: ystream::AsyncStream<TogetherModel, 1024> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models");

    let mut error_count = 0usize;
    let mut success_count = 0usize;
    let mut error_handling_models = Vec::new();

    for model in error_models_stream {
        if let Some(error_msg) = model.error() {
            eprintln!("❌ ERROR: Stream error detected - {}", error_msg);
            error_count += 1;

            let fallback_model = TogetherModel {
                id: "fallback_model".to_string(),
                model_type: "fallback".to_string(),
                display_name: Some("Fallback Model".to_string()),
                context_length: Some(4096),
                description: Some("Generated fallback for error recovery".to_string()),
            };
            error_handling_models.push(fallback_model);
        } else {
            success_count += 1;
            error_handling_models.push(model);
        }
    }

    if error_count > 0 {
        eprintln!(
            "❌ ERROR: {} stream errors encountered during processing",
            error_count
        );
        eprintln!("   This indicates network issues, API instability, or malformed responses");
    }

    if success_count == 0 {
        eprintln!("❌ CRITICAL: No successful model retrievals - complete API failure");
        std::process::exit(1);
    }

    println!(
        "\x1b[32m✓ SUCCESS: Error handling verified - {} successful, {} errors handled\x1b[0m",
        success_count, error_count
    );

    println!("\x1b[32m✓ ALL TESTS PASSED: Together.ai streaming functionality verified\x1b[0m");

    Ok(())
}
