//! Debug test to understand filter parsing issues

use quyc_client::jsonpath::core_evaluator::evaluator::CoreJsonPathEvaluator;

#[test]
fn debug_filter_parsing_step_by_step() {
    println!("Testing filter parsing step by step...");
    
    // Test 1: Simple expression without filter
    println!("\n1. Testing simple expression: $.products");
    match CoreJsonPathEvaluator::new("$.products") {
        Ok(_) => println!("   ✓ Simple expression parsed successfully"),
        Err(e) => println!("   ✗ Simple expression failed: {}", e),
    }
    
    // Test 2: Bracket expression without filter
    println!("\n2. Testing bracket expression: $.products[0]");
    match CoreJsonPathEvaluator::new("$.products[0]") {
        Ok(_) => println!("   ✓ Bracket expression parsed successfully"),
        Err(e) => println!("   ✗ Bracket expression failed: {}", e),
    }
    
    // Test 3: Wildcard bracket expression
    println!("\n3. Testing wildcard bracket: $.products[*]");
    match CoreJsonPathEvaluator::new("$.products[*]") {
        Ok(_) => println!("   ✓ Wildcard bracket parsed successfully"),
        Err(e) => println!("   ✗ Wildcard bracket failed: {}", e),
    }
    
    // Test 4: Filter expression - this should fail
    println!("\n4. Testing filter expression: $.products[?@.price > 15]");
    match CoreJsonPathEvaluator::new("$.products[?@.price > 15]") {
        Ok(_) => println!("   ✓ Filter expression parsed successfully"),
        Err(e) => println!("   ✗ Filter expression failed: {}", e),
    }
    
    // Test 5: Even simpler filter
    println!("\n5. Testing simple filter: $.products[?@]");
    match CoreJsonPathEvaluator::new("$.products[?@]") {
        Ok(_) => println!("   ✓ Simple filter parsed successfully"),
        Err(e) => println!("   ✗ Simple filter failed: {}", e),
    }
}