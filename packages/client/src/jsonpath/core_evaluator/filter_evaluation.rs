//! Filter expression evaluation for `JSONPath`
//!
//! Contains methods for evaluating filter expressions on JSON values.

use serde_json::Value;
use std::collections::HashSet;

use super::engine::{CoreJsonPathEvaluator, JsonPathResult};
use crate::jsonpath::ast::FilterExpression;
use crate::jsonpath::filter::FilterEvaluator;

impl CoreJsonPathEvaluator {
    /// Apply filter expression to a value using parsed FilterExpression
    pub(crate) fn apply_filter_expression(
        &self,
        value: &Value,
        filter_expr: &FilterExpression,
    ) -> JsonPathResult<Vec<Value>> {
        // Use existing FilterEvaluator infrastructure for proper @ context resolution
        match value {
            Value::Array(arr) => {
                let mut results = Vec::new();
                let empty_context = HashSet::new();
                for item in arr.iter() {
                    // Use FilterEvaluator with proper current element context for @
                    if FilterEvaluator::evaluate_predicate_with_context(
                        item,
                        filter_expr,
                        &empty_context,
                    )? {
                        results.push(item.clone());
                    }
                }
                Ok(results)
            }
            Value::Object(obj) => {
                let mut results = Vec::new();
                let empty_context = HashSet::new();
                for item in obj.values() {
                    // Use FilterEvaluator with proper current element context for @
                    if FilterEvaluator::evaluate_predicate_with_context(
                        item,
                        filter_expr,
                        &empty_context,
                    )? {
                        results.push(item.clone());
                    }
                }
                Ok(results)
            }
            _ => Ok(vec![]), // Primitives can't be filtered
        }
    }
}
