//! Literal value tests for value() function
//!
//! Tests that verify literal value handling and expression delegation

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::value::evaluate_value_function;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

// Real evaluator for testing complex expressions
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
    fn test_value_function_literal() {
        let context = json!({});
        let args = vec![FilterExpression::Literal {
            value: FilterValue::String("literal value".to_string()),
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(
            result.unwrap(),
            FilterValue::String("literal value".to_string())
        );

        let args = vec![FilterExpression::Literal {
            value: FilterValue::Integer(123),
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Integer(123));
    }

    #[test]
    fn test_value_function_other_expressions() {
        let context = json!({});

        // Test with a function call expression (should delegate to evaluator)
        let args = vec![FilterExpression::Function {
            name: "length".to_string(),
            args: vec![FilterExpression::Literal {
                value: FilterValue::String("test".to_string()),
            }],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        // Real evaluator should handle function call properly
        assert!(result.is_ok());
    }
}
