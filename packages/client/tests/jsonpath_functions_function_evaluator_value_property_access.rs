//! Property access tests for value() function
//!
//! Tests that verify property path resolution and nested object access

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
    fn test_value_function_property_access() {
        let context = json!({"name": "John", "age": 30});
        let args = vec![FilterExpression::Property {
            path: vec!["name".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::String("John".to_string()));

        let args = vec![FilterExpression::Property {
            path: vec!["age".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Integer(30));
    }

    #[test]
    fn test_value_function_property_null() {
        let context = json!({"value": null});
        let args = vec![FilterExpression::Property {
            path: vec!["value".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Null);
    }

    #[test]
    fn test_value_function_property_missing() {
        let context = json!({"other": "value"});
        let args = vec![FilterExpression::Property {
            path: vec!["missing".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Null);
    }

    #[test]
    fn test_value_function_property_nested() {
        let context = json!({"user": {"profile": {"name": "Alice"}}});
        let args = vec![FilterExpression::Property {
            path: vec![
                "user".to_string(),
                "profile".to_string(),
                "name".to_string(),
            ],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::String("Alice".to_string()));
    }

    #[test]
    fn test_value_function_property_nested_missing() {
        let context = json!({"user": "not an object"});
        let args = vec![FilterExpression::Property {
            path: vec!["user".to_string(), "profile".to_string()],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::Null);
    }

    #[test]
    fn test_value_function_deep_nesting() {
        let context = json!({
            "level1": {
                "level2": {
                    "level3": {
                        "value": "deep"
                    }
                }
            }
        });
        let args = vec![FilterExpression::Property {
            path: vec![
                "level1".to_string(),
                "level2".to_string(),
                "level3".to_string(),
                "value".to_string(),
            ],
        }];
        let result = evaluate_value_function(&context, &args, &real_evaluator);
        assert_eq!(result.unwrap(), FilterValue::String("deep".to_string()));
    }
}
