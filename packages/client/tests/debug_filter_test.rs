#[cfg(test)]
mod filter_debug_tests {
    use quyc_client::jsonpath::core_evaluator::evaluator::CoreJsonPathEvaluator;
    use serde_json::json;

    #[test]
    fn test_filter_progression() {
        let json = json!({
            "products": [
                {"name": "Widget", "price": 10},
                {"name": "Gadget", "price": 20}
            ]
        });

        println!("Testing various JSONPath expressions:");

        // Test 1: Simple property access (should work)
        test_expression(&json, "$.products");

        // Test 2: Wildcard access (should work)
        test_expression(&json, "$.products[*]");

        // Test 3: Index access (should work)
        test_expression(&json, "$.products[0]");

        // Test 4: Simple filter with just @ (minimal case)
        test_expression(&json, "$.products[?@]");

        // Test 5: Filter with @.price (property access)
        test_expression(&json, "$.products[?@.price]");

        // Test 6: Filter with comparison (the failing case)
        test_expression(&json, "$.products[?@.price > 15]");
    }

    fn test_expression(json: &serde_json::Value, expr: &str) {
        println!("\nTesting: {}", expr);
        match CoreJsonPathEvaluator::new(expr) {
            Ok(evaluator) => match evaluator.evaluate(json) {
                Ok(result) => println!("  SUCCESS: {:?}", result),
                Err(e) => println!("  EVAL ERROR: {:?}", e),
            },
            Err(e) => println!("  PARSE ERROR: {:?}", e),
        }
    }
}
