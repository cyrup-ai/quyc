//! Edge case tests for value() function
//!
//! Tests that verify proper handling of Unicode, special characters, and edge cases

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::value::evaluate_value_function;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

// Real evaluator for testing complex expressions (shouldn't be needed for these property tests)
fn real_evaluator(
    context: &serde_json::Value,
    expr: &FilterExpression,
) -> JsonPathResult<FilterValue> {
    FilterEvaluator::evaluate_expression(context, expr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_value_function_unicode_handling() {
        let context = json!({"message": "Hello 世界 🌍"});
        let args = vec![FilterExpression::Property {
            path: vec!["message".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(
            result.unwrap(),
            FilterValue::String("Hello 世界 🌍".to_string())
        );
    }
}
