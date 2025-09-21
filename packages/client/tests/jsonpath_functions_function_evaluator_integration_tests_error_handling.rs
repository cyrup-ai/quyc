//! Error handling integration tests
//!
//! Tests that verify proper error handling for unknown functions and invalid arguments

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::FunctionEvaluator;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

// Real evaluator for testing complex expressions
fn real_evaluator(
    context: &serde_json::Value,
    expr: &FilterExpression,
) -> JsonPathResult<FilterValue> {
    FilterEvaluator::evaluate_expression(context, expr)
}

#[test]
fn test_integration_function_error_handling() {
    let context = json!({});

    // Test unknown function
    let result =
        FunctionEvaluator::evaluate_function_value(&context, "unknown", &[], &real_evaluator);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("unknown function"));

    // Test wrong argument count
    let result =
        FunctionEvaluator::evaluate_function_value(&context, "length", &[], &real_evaluator);
    assert!(result.is_err());
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("exactly one argument")
    );
}
