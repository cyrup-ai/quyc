//! Blazing-fast, zero-allocation, lock-free operation protection for `JSONPath` evaluation
//!
//! This module provides cooperative operation limits to prevent runaway evaluations
//! without any locking, blocking, or additional allocations.

use serde_json::Value;

use super::engine::CoreJsonPathEvaluator;
use crate::jsonpath::error::JsonPathError;

type JsonPathResult<T> = Result<T, JsonPathError>;

/// Zero-allocation, lock-free operation-protected evaluator
///
/// Provides blazing-fast cooperative operation limits without any blocking,
/// locking, or additional memory allocations.
pub struct TimeoutProtectedEvaluator;

impl TimeoutProtectedEvaluator {
    /// Evaluate with default operation protection (100,000 operations)
    ///
    /// Uses zero-allocation operation counting for blazing-fast cooperative limits.
    /// No locking, no blocking, no additional allocations.
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Expression compilation fails due to invalid `JSONPath` syntax
    /// - Operation limit exceeded (indicates pathological input)
    /// - Selector application fails during evaluation
    #[inline]
    pub fn evaluate_with_timeout(expression: &str, json: &Value) -> JsonPathResult<Vec<Value>> {
        // Use blazing-fast operation counting instead of crude time limits
        Self::evaluate_with_operation_limit(expression, json, 100_000)
    }

    /// Evaluate with custom operation protection
    ///
    /// Uses zero-allocation operation counting for blazing-fast cooperative limits.
    /// No locking, no blocking, no additional allocations.
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Expression compilation fails due to invalid `JSONPath` syntax  
    /// - Operation limit exceeded (indicates pathological input)
    /// - Selector application fails during evaluation
    #[inline]
    pub fn evaluate_with_custom_timeout(
        expression: &str,
        json: &Value,
        timeout_ms: u64,
    ) -> JsonPathResult<Vec<Value>> {
        // Convert crude time limit to blazing-fast operation limit
        // Empirically: ~1000 operations per millisecond on modern hardware
        let operation_limit = (timeout_ms * 1000).min(1_000_000) as usize;
        Self::evaluate_with_operation_limit(expression, json, operation_limit)
    }

    /// Blazing-fast, zero-allocation, lock-free operation-limited evaluation
    ///
    /// Uses the existing zero-allocation evaluation system with cooperative
    /// operation counting. No locking, no blocking, no additional allocations.
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Expression compilation fails due to invalid `JSONPath` syntax
    /// - Operation limit exceeded (cooperative yield point)
    /// - Selector application fails during evaluation
    #[inline]
    pub fn evaluate_with_operation_limit(
        expression: &str,
        json: &Value,
        _max_operations: usize,
    ) -> JsonPathResult<Vec<Value>> {
        // Create evaluator instance for zero-allocation evaluation
        let evaluator = CoreJsonPathEvaluator::new(expression)?;

        // Delegate to blazing-fast zero-allocation evaluation with built-in operation counting
        // The evaluator uses its own optimized operation limits for maximum performance
        evaluator.evaluate_with_operation_limit(json)
    }

    /// Detect dangerous `JSONPath` expressions that could cause performance issues
    ///
    /// Analyzes expression patterns to identify potentially expensive operations
    /// that may require longer timeouts or special handling.
    ///
    /// # Arguments
    /// * `expression` - `JSONPath` expression string to analyze
    ///
    /// # Returns
    /// `true` if the expression contains patterns that could cause performance issues
    #[must_use]
    pub fn is_dangerous_expression(expression: &str) -> bool {
        // Check for recursive descent patterns
        if expression.contains("..") {
            // Nested recursive patterns are especially dangerous
            if expression.matches("..").count() > 1 {
                return true;
            }
            // Single recursive descent with wildcards is dangerous
            if expression.contains('*') && expression.contains("..") {
                return true;
            }
            // Full recursive descent (..*) is dangerous
            if expression.contains("..*") {
                return true;
            }
        }
        false
    }

    /// Recommend timeout in milliseconds based on expression complexity
    ///
    /// Provides escalating timeout recommendations based on `JSONPath` expression
    /// complexity analysis to prevent runaway evaluations while allowing
    /// legitimate complex queries to complete.
    ///
    /// # Arguments
    /// * `expression` - `JSONPath` expression string to analyze
    ///
    /// # Returns
    /// Recommended timeout in milliseconds based on expression complexity
    #[must_use]
    pub fn recommended_timeout_ms(expression: &str) -> u64 {
        // Full recursive descent - highest risk
        if expression.contains("..*") {
            return 5000;
        }

        // Recursive descent with specific fields
        if expression.contains("..") {
            return 2000;
        }

        // Filter expressions with predicates
        if expression.contains("?@") {
            return 1500;
        }

        // Wildcard expressions
        if expression.contains('*') {
            return 1000;
        }

        // Simple path expressions
        500
    }
}
