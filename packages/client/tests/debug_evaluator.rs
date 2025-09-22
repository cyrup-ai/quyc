use quyc_client::jsonpath::CoreJsonPathEvaluator;

#[test]
fn test_core_evaluator_directly() {
    let json_data = r#"{
        "data": {
            "items": [
                {"books": [{"title": "Book1"}, {"title": "Book2"}]},
                {"books": [{"title": "Book3"}]}
            ]
        }
    }"#;

    let json_value: serde_json::Value = serde_json::from_str(json_data).unwrap();
    
    // Test the CoreJsonPathEvaluator directly
    let evaluator = CoreJsonPathEvaluator::new("$..books[0]").unwrap();
    
    // Debug: Print the parsed selectors
    println!("Parsed selectors for '$..books[0]':");
    for (i, selector) in evaluator.selectors().iter().enumerate() {
        println!("  Selector {}: {:?}", i, selector);
    }
    
    let matches = evaluator.evaluate(&json_value).unwrap();
    
    println!("CoreJsonPathEvaluator found {} matches:", matches.len());
    for (i, m) in matches.iter().enumerate() {
        println!("Match {}: {}", i, serde_json::to_string_pretty(m).unwrap());
    }
    
    // Also test a simpler expression for comparison
    let evaluator2 = CoreJsonPathEvaluator::new("$.data.items[0].books[0]").unwrap();
    let matches2 = evaluator2.evaluate(&json_value).unwrap();
    
    println!("\nSimple path '$.data.items[0].books[0]' found {} matches:", matches2.len());
    for (i, m) in matches2.iter().enumerate() {
        println!("Match {}: {}", i, serde_json::to_string_pretty(m).unwrap());
    }
    
    // Also test recursive descent without array indexing
    let evaluator3 = CoreJsonPathEvaluator::new("$..books").unwrap();
    
    // Debug: Print the parsed selectors for $..books
    println!("\nParsed selectors for '$..books':");
    for (i, selector) in evaluator3.selectors().iter().enumerate() {
        println!("  Selector {}: {:?}", i, selector);
    }
    
    let matches3 = evaluator3.evaluate(&json_value).unwrap();
    
    println!("\nRecursive descent '$..books' found {} matches:", matches3.len());
    for (i, m) in matches3.iter().enumerate() {
        println!("Match {}: {}", i, serde_json::to_string_pretty(m).unwrap());
    }
    
    // Test expected to pass - should find 2 matches for $..books[0]
    assert_eq!(matches.len(), 2, "Should find 2 books[0] matches");
}