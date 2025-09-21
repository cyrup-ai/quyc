//! Current context tests for value() function
//!
//! Tests that verify current context (@) expression handling

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::value::evaluate_value_function;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

// Real evaluator for testing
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
    fn test_value_function_current_context() {
        let context = json!({"test": "value"});
        let args = vec![FilterExpression::Current];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Null); // Objects convert to null
    }

    #[test]
    fn test_value_function_current_context_primitive() {
        let context = json!("string value");
        let args = vec![FilterExpression::Current];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(
            result.unwrap(),
            FilterValue::String("string value".to_string())
        );

        let context = json!(42);
        let args = vec![FilterExpression::Current];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Integer(42));
    }
}
