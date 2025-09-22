//! Debug test to verify JSONPath compilation for $[*] expression

use quyc_client::jsonpath::parser::JsonPathParser;

#[test]
fn test_wildcard_compilation() {
    let expression = "$[*]";
    println!("Testing expression: '{}'", expression);

    let compiled = JsonPathParser::compile(expression).expect("Should compile successfully");

    println!("Original: '{}'", compiled.original());
    println!("Selectors: {:?}", compiled.selectors());
    println!("is_array_stream: {}", compiled.is_array_stream());

    // Verify compilation results
    assert_eq!(compiled.original(), "$[*]");
    assert_eq!(compiled.selectors().len(), 2); // Should be [Root, Wildcard]

    // Check first selector is Root
    assert!(matches!(
        compiled.selectors()[0],
        quyc_client::jsonpath::ast::JsonSelector::Root
    ));

    // Check second selector is Wildcard
    assert!(matches!(
        compiled.selectors()[1],
        quyc_client::jsonpath::ast::JsonSelector::Wildcard
    ));

    // Most importantly: this should be detected as array stream
    assert!(
        compiled.is_array_stream(),
        "Expression $[*] should be detected as array stream!"
    );

    println!("✅ All assertions passed - compilation is working correctly");
}

#[test]
fn test_streaming_detection_logic() {
    use quyc_client::jsonpath::ast::JsonSelector;

    // Test the exact logic from compiler.rs
    let selectors = vec![JsonSelector::Root, JsonSelector::Wildcard];

    let is_array_stream = selectors.iter().any(|s| {
        matches!(
            s,
            JsonSelector::Wildcard | JsonSelector::Slice { .. } | JsonSelector::Filter { .. }
        )
    });

    println!("Streaming detection result: {}", is_array_stream);
    assert!(
        is_array_stream,
        "Wildcard selector should trigger streaming detection!"
    );

    println!("✅ Streaming detection logic is working correctly");
}
