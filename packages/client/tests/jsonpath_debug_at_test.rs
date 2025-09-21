//! Test for @ token parsing in JSONPath filters

use quyc::Quyc;
use serde::{Deserialize, Serialize};
use ystream::prelude::MessageChunk;

#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[allow(dead_code)]
struct TestModel {
    #[serde(rename = "type")]
    model_type: String,
    id: String,
    value: f64,
}

impl MessageChunk for TestModel {
    fn bad_chunk(error: String) -> Self {
        TestModel {
            model_type: "error".to_string(),
            id: error,
            value: 0.0,
        }
    }

    fn error(&self) -> Option<&str> {
        if self.model_type == "error" {
            Some(&self.id)
        } else {
            None
        }
    }
}

#[tokio::test]
async fn test_together_ai_jsonpath_streaming() {
    // Test with actual Together.ai API using the user's API key
    let api_key = std::env::var("TOGETHER_API_KEY").expect("TOGETHER_API_KEY must be set");

    println!("Testing Together.ai JSONPath streaming with API key...");

    // Test simple array streaming that should return 90 models
    let models_stream = Quyc::array_stream("$[*]")
        .auth(quyc::Auth::bearer(api_key.clone()))
        .get::<TestModel>("https://api.together.xyz/v1/models");

    let results: Vec<TestModel> = models_stream.collect();

    println!(
        "JSONPath $[*] returned {} results (should be 90)",
        results.len()
    );

    // Check for errors in results
    let mut error_count = 0;
    for (i, model) in results.iter().enumerate() {
        if let Some(error) = model.error() {
            println!("Error in result {}: {}", i, error);
            error_count += 1;
        }
    }

    if error_count > 0 {
        panic!("Found {} errors in JSONPath results", error_count);
    }

    if results.is_empty() {
        panic!("JSONPath streaming returned 0 results - completely broken!");
    }

    println!(
        "✅ JSONPath streaming processed {} models successfully",
        results.len()
    );
}
