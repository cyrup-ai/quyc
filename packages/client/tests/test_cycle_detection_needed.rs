//! Test to verify if cycle detection is actually needed for recursive descent

use quyc_client::jsonpath::core_evaluator::evaluator::CoreJsonPathEvaluator;
use serde_json::json;

#[test]
fn test_deep_nesting_recursion_limit() {
    println!("Testing deep nesting (200 levels)...");

    // Create deeply nested structure (200 levels)
    let mut deep_json = json!("leaf");
    for i in 0..200 {
        deep_json = json!({ format!("level{}", i): deep_json });
    }

    let evaluator = CoreJsonPathEvaluator::new("$..leaf").expect("Failed to create evaluator");
    let start = std::time::Instant::now();

    match evaluator.evaluate(&deep_json) {
        Ok(results) => {
            let duration = start.elapsed();
            println!(
                "  ✓ Completed successfully with {} results in {:?}",
                results.len(),
                duration
            );
            assert!(duration.as_secs() < 5, "Should complete within 5 seconds");
        }
        Err(e) => {
            let duration = start.elapsed();
            println!("  ✗ Failed with error: {} in {:?}", e, duration);
            // This is actually expected if recursion limits are working
        }
    }
}

#[test]
fn test_wide_structure_performance() {
    println!("Testing wide structure (1000 properties)...");

    // Create wide structure (many siblings)
    let mut wide_json = json!({});
    for i in 0..1000 {
        wide_json[format!("key{}", i)] = json!(format!("value{}", i));
    }

    let evaluator = CoreJsonPathEvaluator::new("$..value0").expect("Failed to create evaluator");
    let start = std::time::Instant::now();

    match evaluator.evaluate(&wide_json) {
        Ok(results) => {
            let duration = start.elapsed();
            println!(
                "  ✓ Completed successfully with {} results in {:?}",
                results.len(),
                duration
            );
            assert!(duration.as_secs() < 5, "Should complete within 5 seconds");
        }
        Err(e) => {
            let duration = start.elapsed();
            println!("  ✗ Failed with error: {} in {:?}", e, duration);
        }
    }
}

#[test]
fn test_complex_nested_structure() {
    println!("Testing complex nested structure...");

    let complex_json = json!({
        "level1": {
            "level2": {
                "level3": {
                    "target": "found",
                    "array": [
                        {"nested": {"target": "also_found"}},
                        {"nested": {"target": "another"}}
                    ]
                }
            }
        }
    });

    let evaluator = CoreJsonPathEvaluator::new("$..target").expect("Failed to create evaluator");
    let start = std::time::Instant::now();

    match evaluator.evaluate(&complex_json) {
        Ok(results) => {
            let duration = start.elapsed();
            println!(
                "  ✓ Completed successfully with {} results in {:?}",
                results.len(),
                duration
            );
            assert!(
                duration.as_millis() < 1000,
                "Should complete within 1 second"
            );
            assert_eq!(results.len(), 3, "Should find exactly 3 target values");
        }
        Err(e) => {
            let duration = start.elapsed();
            println!("  ✗ Failed with error: {} in {:?}", e, duration);
            panic!("Should not fail on normal nested structure");
        }
    }
}
