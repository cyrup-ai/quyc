use quyc_client::jsonpath::CoreJsonPathEvaluator;
use serde_json::json;

#[test]
fn test_jsonpath_array_evaluation() {
    // Test with the exact JSON structure that Together AI returns
    let test_json = json!([
        {"id": "model1", "object": "model", "type": "chat"},
        {"id": "model2", "object": "model", "type": "completion"}
    ]);

    println!("Testing JSONPath with Together AI-like JSON:");
    println!("{}", serde_json::to_string_pretty(&test_json).unwrap());

    // Test $[*] expression
    let evaluator = CoreJsonPathEvaluator::new("$[*]").unwrap();
    let results = evaluator.evaluate(&test_json).unwrap();

    println!("\nJSONPath $[*] results: {} items", results.len());
    for (i, result) in results.iter().enumerate() {
        println!("  [{}]: {}", i, result);
    }

    assert_eq!(results.len(), 2, "Should find 2 items in array");
}

#[test]
fn test_jsonpath_simple_array() {
    // Test with a simple array
    let simple_array = json!([1, 2, 3]);
    println!("\nTesting with simple array: {}", simple_array);

    let evaluator = CoreJsonPathEvaluator::new("$[*]").unwrap();
    let simple_results = evaluator.evaluate(&simple_array).unwrap();

    println!("Simple array results: {} items", simple_results.len());
    for (i, result) in simple_results.iter().enumerate() {
        println!("  [{}]: {}", i, result);
    }

    assert_eq!(
        simple_results.len(),
        3,
        "Should find 3 items in simple array"
    );
}

#[test]
fn test_jsonpath_root_selector() {
    let test_json = json!([1, 2, 3]);

    // Test root selector first
    let root_evaluator = CoreJsonPathEvaluator::new("$").unwrap();
    let root_results = root_evaluator.evaluate(&test_json).unwrap();

    println!("Root selector results: {} items", root_results.len());
    for (i, result) in root_results.iter().enumerate() {
        println!("  [{}]: {}", i, result);
    }

    assert_eq!(root_results.len(), 1, "Root selector should return 1 item");
    assert_eq!(
        root_results[0], test_json,
        "Root selector should return the entire JSON"
    );
}
