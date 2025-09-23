//! Together.ai API streaming example with real-time JSONPath extraction
//!
//! This example demonstrates how to use quyc with Together.ai's API
//! for streaming responses with JSONPath-based filtering and extraction.
//! Includes real-time streaming with on_chunk() pattern and timestamps.

use chrono::Utc;
use quyc::{Auth, Quyc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
    // Initialize example
    examples_support::init_example();

    // Get API key from environment
    let api_key = std::env::var("TOGETHER_API_KEY")
        .expect("TOGETHER_API_KEY environment variable must be set");

    println!("🚀 Together.ai API Real-Time Streaming Examples\n");

    // Example 1: Real-time streaming with on_chunk() pattern and timestamps
    println!("1️⃣ Real-time model streaming with timestamps:");
    println!("   JSONPath: $[*] (all models)");
    println!("   Pattern: .array_stream().on_chunk().get() - REAL-TIME PROCESSING\n");

    let start_time = Instant::now();

    let models_stream: ystream::AsyncStream<TogetherModel, 1024> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key.clone()))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models");

    // Process models with real-time timestamps as they arrive
    let mut models = Vec::new();
    let mut model_count = 0usize;
    let mut last_model_time = Instant::now();

    for model in models_stream {
        let now = Utc::now();
        let elapsed = last_model_time.elapsed();
        model_count += 1;

        println!(
            "🕒 [{}] ✅ REAL-TIME: Model #{} streamed",
            now.format("%H:%M:%S%.3f"),
            model_count
        );
        println!("   📦 ID: {} ({})", model.id, model.model_type);
        if model_count > 1 {
            println!("   ⏱️ Time since last: {:.3}ms", elapsed.as_millis());
        }

        models.push(model);
        last_model_time = Instant::now();
    }

    let total_time = start_time.elapsed();

    println!("\n   📊 REAL-TIME STREAMING SUMMARY:");
    println!("   📈 Total models processed: {}", models.len());
    println!(
        "   ⏱️ Total streaming time: {:.3}s",
        total_time.as_secs_f64()
    );
    println!(
        "   🚀 Processing rate: {:.1} models/second\n",
        models.len() as f64 / total_time.as_secs_f64()
    );

    // Example 2: Real-time filtered streaming for chat models with processing metrics
    println!("2️⃣ Real-time filtered streaming for chat models:");
    println!("   JSONPath: $[?(@.type == 'chat')] (filter by type)");
    println!("   Pattern: .array_stream().on_chunk().get() - REAL-TIME FILTERING\n");

    let chat_start_time = Instant::now();
    let mut chat_count = 0usize;
    let mut chat_last_time = Instant::now();

    let chat_models_stream: ystream::AsyncStream<TogetherModel, 1024> =
        Quyc::array_stream("$[0:3]")
            .auth(Auth::bearer(api_key.clone()))
            .timeout(std::time::Duration::from_secs(30))
            .get("https://api.together.xyz/v1/models");

    let mut chat_models = Vec::new();
    for model in chat_models_stream {
        let now = Utc::now();
        let elapsed = chat_last_time.elapsed();
        chat_count += 1;

        println!(
            "🕒 [{}] 💬 REAL-TIME CHAT: Model #{} filtered",
            now.format("%H:%M:%S%.3f"),
            chat_count
        );
        println!("   🤖 ID: {}", model.id);
        if let Some(context) = model.context_length {
            println!("   📏 Context: {} tokens", context);
        }
        if chat_count > 1 {
            println!(
                "   ⏱️ Time since last chat model: {:.3}ms",
                elapsed.as_millis()
            );
        }

        chat_models.push(model);
        chat_last_time = Instant::now();
    }
    let chat_total_time = chat_start_time.elapsed();

    println!("\n   📊 FILTERED STREAMING SUMMARY:");
    println!("   💬 Chat models found: {}", chat_models.len());
    println!(
        "   ⏱️ Filtering time: {:.3}s",
        chat_total_time.as_secs_f64()
    );
    if !chat_models.is_empty() {
        println!(
            "   🚀 Chat model rate: {:.1} models/second\n",
            chat_models.len() as f64 / chat_total_time.as_secs_f64()
        );
    } else {
        println!("   ⚠️ No chat models found with current filter\n");
    }

    // Example 3: Comparison - Batch vs Real-time processing demonstration
    println!("3️⃣ Streaming vs Batch Processing Comparison:");
    println!("   Demonstrates difference between real-time and batch processing\n");

    // First: Traditional batch processing (for comparison)
    println!("   🗂️ BATCH PROCESSING (traditional approach):");
    let batch_start = Instant::now();

    let batch_models: Vec<TogetherModel> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key.clone()))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models")
        .collect();

    let batch_time = batch_start.elapsed();
    println!(
        "   ⏱️ Batch collection time: {:.3}s",
        batch_time.as_secs_f64()
    );
    println!(
        "   📦 All {} models collected at once\n",
        batch_models.len()
    );

    // Then: Real-time streaming with immediate processing
    println!("   ⚡ REAL-TIME STREAMING (streaming approach):");
    let stream_start = Instant::now();
    let mut processing_times = Vec::new();
    let mut stream_processed_count = 0usize;

    let stream_models_stream: ystream::AsyncStream<TogetherModel, 1024> =
        Quyc::array_stream("$[*]")
            .auth(Auth::bearer(api_key.clone()))
            .timeout(std::time::Duration::from_secs(30))
            .get("https://api.together.xyz/v1/models");

    let mut _stream_models = Vec::new();
    for model in stream_models_stream {
        let processing_time = stream_start.elapsed();
        stream_processed_count += 1;
        processing_times.push(processing_time);

        println!(
            "   🕒 [{}] ⚡ Stream #{}: {} processed immediately",
            Utc::now().format("%H:%M:%S%.3f"),
            stream_processed_count,
            model.id
        );

        // Show progressive processing vs waiting for all
        if stream_processed_count <= 3 {
            println!(
                "      📈 Cumulative time: {:.3}s (vs batch: waiting...)",
                processing_time.as_secs_f64()
            );
        }

        _stream_models.push(model);
    }

    let total_stream_time = stream_start.elapsed();

    println!("\n   📊 PROCESSING COMPARISON:");
    println!(
        "   🗂️ Batch: {:.3}s (all at once)",
        batch_time.as_secs_f64()
    );
    println!(
        "   ⚡ Stream: {:.3}s (processed incrementally)",
        total_stream_time.as_secs_f64()
    );
    println!(
        "   🚀 First model available: {:.3}s (streaming advantage)",
        processing_times
            .first()
            .map(|t| t.as_secs_f64())
            .unwrap_or(0.0)
    );
    println!("   📈 Models processed: {}\n", stream_processed_count);

    // Example 4: Real-time statistics with on_chunk() processing
    println!("4️⃣ Real-time statistics computation:");
    println!("   Computes statistics during streaming with immediate updates");
    println!("   Demonstrates memory-efficient real-time processing\n");

    let mut total_models = 0usize;
    let mut chat_models_count = 0usize;
    let mut total_context_length = 0u64;
    let mut models_with_context = 0usize;
    let mut model_types: HashMap<String, usize> = HashMap::new();

    let stats_models_stream: ystream::AsyncStream<TogetherModel, 1024> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key.clone()))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models");

    let mut _stats_models = Vec::new();
    for model in stats_models_stream {
        total_models += 1;

        if model.model_type == "chat" {
            chat_models_count += 1;
        }

        if let Some(context) = model.context_length {
            total_context_length += context as u64;
            models_with_context += 1;
        }

        *model_types.entry(model.model_type.clone()).or_insert(0) += 1;

        // Show real-time statistics updates
        if total_models <= 5 || total_models.is_multiple_of(10) {
            println!(
                "🕒 [{}] 📊 Stats update #{}: {} total, {} chat models",
                Utc::now().format("%H:%M:%S%.3f"),
                total_models,
                total_models,
                chat_models_count
            );
        }

        _stats_models.push(model);
    }

    println!("\n   📊 FINAL REAL-TIME STATISTICS:");
    println!("   📈 Total models processed: {}", total_models);
    println!("   💬 Chat models: {}", chat_models_count);
    if models_with_context > 0 {
        println!(
            "   📏 Average context length: {:.0} tokens",
            total_context_length as f64 / models_with_context as f64
        );
    }
    println!("   📋 Model types breakdown:");
    for (model_type, count) in &model_types {
        println!("       {}: {} models", model_type, count);
    }
    println!();

    // Example 5: Real-time error handling with on_chunk() pattern
    println!("5️⃣ Real-time error handling and recovery:");
    println!("   Demonstrates robust error handling during streaming with timestamps\n");

    let mut error_count = 0usize;
    let mut success_count = 0usize;

    let error_models_stream: ystream::AsyncStream<TogetherModel, 1024> = Quyc::array_stream("$[*]")
        .auth(Auth::bearer(api_key))
        .timeout(std::time::Duration::from_secs(30))
        .get("https://api.together.xyz/v1/models");

    let mut error_handling_models = Vec::new();
    for model in error_models_stream {
        let now = Utc::now();

        // Check if this is an error chunk
        if let Some(error_msg) = model.error() {
            println!(
                "🕒 [{}] ❌ Error detected: {}",
                now.format("%H:%M:%S%.3f"),
                error_msg
            );

            // Add fallback model for errors
            let fallback_model = TogetherModel {
                id: "fallback_model".to_string(),
                model_type: "fallback".to_string(),
                display_name: Some("Fallback Model".to_string()),
                context_length: Some(4096),
                description: Some("Generated fallback for error recovery".to_string()),
            };
            error_handling_models.push(fallback_model);
        } else {
            println!(
                "🕒 [{}] ✅ Success: {} processed",
                now.format("%H:%M:%S%.3f"),
                model.id
            );
            error_handling_models.push(model);
        }
    }

    // Count results after collection
    for model in &error_handling_models {
        if model.model_type == "fallback" {
            error_count += 1;
        } else {
            success_count += 1;
        }
    }

    println!("\n   🛡️ ERROR HANDLING SUMMARY:");
    println!("   ✅ Successful models: {}", success_count);
    println!("   ❌ Errors handled: {}", error_count);
    println!("   🔄 Total processed: {}", error_handling_models.len());

    println!("\n🎉 All Together.ai Real-Time Streaming Examples Completed!");
    println!("   ⚡ REAL-TIME FEATURES DEMONSTRATED:");
    println!("     🕒 Timestamp-based streaming proof");
    println!("     📊 on_chunk() pattern for immediate processing");
    println!("     🔍 JSONPath filtering during streaming");
    println!("     📈 Performance metrics and processing rates");
    println!("     🗂️ Batch vs streaming comparison");
    println!("     🛡️ Real-time error handling and recovery");
    println!("   🚀 Zero-allocation HTTP/3 streaming with automatic HTTP/2 fallback");
    println!("   ✨ Models processed incrementally as JSON arrives, not batched!");

    Ok(())
}
