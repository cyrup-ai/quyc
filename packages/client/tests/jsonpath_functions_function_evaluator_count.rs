//! Count function tests for JSONPath function evaluator

use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::count::evaluate_count_function;
use quyc_client::jsonpath::parser::{FilterExpression, FilterValue};
use serde_json::json;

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
    fn test_count_function_wrong_arg_count() {
        let context = json!({});
        let args = vec![];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("exactly one argument")
        );
    }

    #[test]
    fn test_count_function_array() {
        let context = json!([1, 2, 3, 4, 5]);
        let args = vec![FilterExpression::Current];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(5.0));
    }

    #[test]
    fn test_count_function_object() {
        let context = json!({"a": 1, "b": 2});
        let args = vec![FilterExpression::Current];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(2.0));
    }

    #[test]
    fn test_count_function_string() {
        let context = json!("hello");
        let args = vec![FilterExpression::Literal {
            value: FilterValue::String("test".to_string()),
        }];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(4.0));
    }

    #[test]
    fn test_count_function_null() {
        let context = json!(null);
        let args = vec![FilterExpression::Literal {
            value: FilterValue::Null,
        }];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(0.0));
    }

    #[test]
    fn test_count_function_boolean() {
        let context = json!(true);
        let args = vec![FilterExpression::Literal {
            value: FilterValue::Boolean(true),
        }];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(1.0));
    }

    #[test]
    fn test_count_function_empty_array() {
        let context = json!([]);
        let args = vec![FilterExpression::Current];
        let result = evaluate_count_function(&context, &args, &real_evaluator);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), FilterValue::Number(0.0));
    }
}
