//! Basic tests for regex functions
use quyc_client::jsonpath::error::JsonPathResult;
use quyc_client::jsonpath::filter::FilterEvaluator;
use quyc_client::jsonpath::functions::function_evaluator::regex_functions::{
    evaluate_match_function, evaluate_search_function,
};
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
fn test_match_function_wrong_arg_count() {
    let context = json!({});
    let args = vec![];
    let result = evaluate_match_function(&context, &args, &real_evaluator);
    assert!(result.is_err());
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("exactly two arguments")
    );

    let args = vec![FilterExpression::Literal {
        value: FilterValue::String("test".to_string()),
    }];
    let result = evaluate_match_function(&context, &args, &real_evaluator);
    assert!(result.is_err());
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("exactly two arguments")
    );
}

#[test]
fn test_search_function_wrong_arg_count() {
    let context = json!({});
    let args = vec![];
    let result = evaluate_search_function(&context, &args, &real_evaluator);
    assert!(result.is_err());

    let args = vec![FilterExpression::Literal {
        value: FilterValue::String("test".to_string()),
    }];
    let result = evaluate_search_function(&context, &args, &real_evaluator);
    assert!(result.is_err());
}

#[test]
fn test_match_function_valid_pattern() {
    let context = json!({});
    let args = vec![
        FilterExpression::Literal {
            value: FilterValue::String("hello world".to_string()),
        },
        FilterExpression::Literal {
            value: FilterValue::String("^hello".to_string()),
        },
    ];
    let result = evaluate_match_function(&context, &args, &real_evaluator);
    assert_eq!(result.unwrap(), FilterValue::Boolean(true));
}
#[test]
fn test_match_function_no_match() {
    let context = json!({});
    let args = vec![
        FilterExpression::Literal {
            value: FilterValue::String("hello world".to_string()),
        },
        FilterExpression::Literal {
            value: FilterValue::String("^world".to_string()),
        },
    ];
    let result = evaluate_match_function(&context, &args, &real_evaluator);
    assert_eq!(result.unwrap(), FilterValue::Boolean(false));
}

#[test]
fn test_search_function_valid_pattern() {
    let context = json!({});
    let args = vec![
        FilterExpression::Literal {
            value: FilterValue::String("hello world".to_string()),
        },
        FilterExpression::Literal {
            value: FilterValue::String("world".to_string()),
        },
    ];
    let result = evaluate_search_function(&context, &args, &real_evaluator);
    assert_eq!(result.unwrap(), FilterValue::Boolean(true));
}

#[test]
fn test_search_function_no_match() {
    let context = json!({});
    let args = vec![
        FilterExpression::Literal {
            value: FilterValue::String("hello world".to_string()),
        },
        FilterExpression::Literal {
            value: FilterValue::String("xyz".to_string()),
        },
    ];
    let result = evaluate_search_function(&context, &args, &real_evaluator);
    assert_eq!(result.unwrap(), FilterValue::Boolean(false));
}
