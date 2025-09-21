//! Argument validation tests for value() function
//!
//! Tests that verify proper argument count validation

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::value::evaluate_value_function;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

// Real evaluator for testing complex expressions (shouldn't be called for argument validation errors)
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
    fn test_value_function_wrong_arg_count() {
        let context = json!({});
        let args = vec![];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("exactly one argument")
        );

        let args = vec![
            FilterExpression::Literal {
                value: FilterValue::String("test".to_string()),
            },
            FilterExpression::Literal {
                value: FilterValue::String("extra".to_string()),
            },
        ];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("exactly one argument")
        );
    }
}
