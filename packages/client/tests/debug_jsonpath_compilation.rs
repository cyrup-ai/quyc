use quyc_client::jsonpath::{JsonPathParser, JsonSelector};

#[test]
fn test_jsonpath_compilation_debug() {
    env_logger::init();
    
    // Test the exact expression used in together_ai example
    let compiled = JsonPathParser::compile("$[*]").expect("Should compile successfully");
    
    println!("Original: '{}'", compiled.original());
    println!("Selectors: {:?}", compiled.selectors());
    println!("is_array_stream: {}", compiled.is_array_stream());
    
    // Verify compilation results
    assert_eq!(compiled.original(), "$[*]");
    assert_eq!(compiled.selectors().len(), 2);
    
    // Check selectors
    assert!(matches!(compiled.selectors()[0], JsonSelector::Root));
    assert!(matches!(compiled.selectors()[1], JsonSelector::Wildcard));
    
    // Most importantly: this should be detected as array stream
    assert!(
        compiled.is_array_stream(),
        "Expression $[*] should be detected as array stream!"
    );
}

#[test]
fn test_streaming_detection_logic() {
    // Test the exact logic from compiler.rs
    let selectors = [JsonSelector::Root, JsonSelector::Wildcard];
    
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
}