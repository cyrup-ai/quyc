//! JSONPath Compilation Error Tests
//!
//! Tests for JsonArrayStream constructor error handling and compilation error scenarios.
//! Validates that the new constructor properly propagates JSONPath compilation errors.

use quyc_client::jsonpath::{JsonArrayStream, JsonPathError};

#[test]
fn test_jsonpath_compilation_errors() {
    // Test empty expression
    let result = JsonArrayStream::<serde_json::Value>::new("");
    assert!(result.is_err());
    match result.unwrap_err() {
        JsonPathError::InvalidExpression {
            message, position, ..
        } => {
            assert!(message.contains("empty expression not allowed"));
            assert_eq!(position, Some(0));
        }
        _ => panic!("Expected InvalidExpression error"),
    }

    // Test invalid syntax
    let result2 = JsonArrayStream::<serde_json::Value>::new("$.invalid[syntax");
    assert!(result2.is_err());

    // Test @ outside filter context
    let result3 = JsonArrayStream::<serde_json::Value>::new("@.invalid");
    assert!(result3.is_err());
    match result3.unwrap_err() {
        JsonPathError::InvalidExpression { message, .. } => {
            assert!(
                message.contains(
                    "current node identifier '@' is only valid within filter expressions"
                )
            );
        }
        _ => panic!("Expected InvalidExpression error"),
    }
}

#[test]
fn test_valid_expressions_still_work() {
    // Test that valid expressions still compile successfully
    let valid_expressions = [
        "$.data[*]",
        "$.users[?(@.active)]",
        "$.items[0]",
        "$.store.books[*].title",
        "$..name",
    ];

    for expr in valid_expressions {
        let result4 = JsonArrayStream::<serde_json::Value>::new(expr);
        assert!(
            result4.is_ok(),
            "Valid expression '{}' should compile successfully",
            expr
        );
    }
}

#[test]
fn test_compilation_error_propagation() {
    // Test that compilation errors are properly propagated with context
    let invalid_expressions = [
        ("", "empty expression"),
        ("$.invalid[", "unclosed bracket"),
        ("@.outside", "current node identifier outside filter"),
        ("$.data[?]", "empty filter expression"),
        ("$.data[?(@.]", "incomplete property access"),
    ];

    for (expr, description) in invalid_expressions {
        let result5 = JsonArrayStream::<serde_json::Value>::new(expr);
        assert!(
            result5.is_err(),
            "Invalid expression '{}' ({}) should return error",
            expr,
            description
        );
    }
}
