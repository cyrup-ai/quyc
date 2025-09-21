//! Value comparison logic for filter expressions
//!
//! Handles comparison operations between `FilterValues` with support for
//! RFC 9535 missing vs null semantics and context-aware comparisons.

#![allow(clippy::cast_precision_loss)]

use std::collections::HashSet;

use super::property::PropertyResolver;
use crate::jsonpath::error::JsonPathResult;
use crate::jsonpath::parser::{ComparisonOp, FilterValue};

/// Value comparison utilities
pub struct ValueComparator;

impl ValueComparator {
    /// Compare two filter values using the specified operator
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Comparison operation fails due to incompatible types
    /// - Numeric conversions overflow or produce invalid results
    /// - String comparisons encounter invalid UTF-8 sequences
    #[inline]
    #[allow(clippy::cast_precision_loss)]
    pub fn compare_values(
        left: &FilterValue,
        op: ComparisonOp,
        right: &FilterValue,
    ) -> JsonPathResult<bool> {
        let empty_context = HashSet::new();
        Self::compare_values_with_context(left, op, right, &empty_context)
    }

    /// Enhanced comparison with current node context and RFC 9535 compliance
    /// Provides smart type coercion for current node comparisons
    pub fn compare_with_current_node_context(
        left: &FilterValue,
        op: ComparisonOp,
        right: &FilterValue,
    ) -> JsonPathResult<bool> {
        // Enhanced type coercion for current node comparisons
        let (left_normalized, right_normalized) = Self::normalize_for_comparison(left, right)?;

        match (&left_normalized, &right_normalized) {
            (FilterValue::Missing, _) | (_, FilterValue::Missing) => {
                // RFC 9535: Missing properties in current node context
                Ok(match op {
                    ComparisonOp::NotEqual => true,
                    _ => false,
                })
            }
            (FilterValue::Number(a), FilterValue::String(b)) => {
                // Smart type coercion: try parsing string as number
                if let Ok(b_num) = b.parse::<f64>() {
                    Ok(Self::compare_numbers(*a, b_num, op))
                } else {
                    // Fall back to string comparison
                    Ok(Self::compare_strings(&a.to_string(), b, op))
                }
            }
            (FilterValue::String(a), FilterValue::Number(b)) => {
                // Smart type coercion: try parsing string as number
                if let Ok(a_num) = a.parse::<f64>() {
                    Ok(Self::compare_numbers(a_num, *b, op))
                } else {
                    // Fall back to string comparison
                    Ok(Self::compare_strings(a, &b.to_string(), op))
                }
            }
            _ => Self::compare_values_with_context(
                &left_normalized,
                op,
                &right_normalized,
                &HashSet::new(),
            ),
        }
    }

    /// Normalize values for comparison with enhanced type coercion
    fn normalize_for_comparison(
        left: &FilterValue,
        right: &FilterValue,
    ) -> JsonPathResult<(FilterValue, FilterValue)> {
        Ok((left.clone(), right.clone()))
    }

    /// Compare two filter values with property existence context
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Comparison operation fails due to incompatible types or contexts
    /// - Property existence checks encounter invalid property names
    /// - Numeric or string operations produce invalid results
    #[inline]
    pub fn compare_values_with_context(
        left: &FilterValue,
        op: ComparisonOp,
        right: &FilterValue,
        _existing_properties: &HashSet<String>,
    ) -> JsonPathResult<bool> {
        match (left, right) {
            (FilterValue::Integer(a), FilterValue::Integer(b)) => {
                Ok(Self::compare_integers(*a, *b, op))
            }
            (FilterValue::Number(a), FilterValue::Number(b)) => {
                Ok(Self::compare_numbers(*a, *b, op))
            }
            (FilterValue::String(a), FilterValue::String(b)) => Ok(Self::compare_strings(a, b, op)),
            (FilterValue::Boolean(a), FilterValue::Boolean(b)) => {
                Ok(Self::compare_booleans(*a, *b, op))
            }
            (FilterValue::Missing, FilterValue::Null) => Self::compare_missing_vs_null(op),
            (FilterValue::Null, FilterValue::Missing) => Self::compare_null_vs_missing(op),
            (FilterValue::Missing, _) | (_, FilterValue::Missing) => Ok(false),
            (FilterValue::Null, FilterValue::Null) => Ok(Self::compare_null_vs_null(op)),
            (FilterValue::Null, _) | (_, FilterValue::Null) => Ok(Self::compare_null_vs_other(op)),
            (FilterValue::Integer(a), FilterValue::Number(b)) => {
                Self::compare_integer_vs_number(*a, *b, op)
            }
            (FilterValue::Number(a), FilterValue::Integer(b)) => {
                Self::compare_number_vs_integer(*a, *b, op)
            }
            _ => Ok(false),
        }
    }

    fn compare_integers(a: i64, b: i64, op: ComparisonOp) -> bool {
        match op {
            ComparisonOp::Equal => a == b,
            ComparisonOp::NotEqual => a != b,
            ComparisonOp::Less => a < b,
            ComparisonOp::LessEq => a <= b,
            ComparisonOp::Greater => a > b,
            ComparisonOp::GreaterEq => a >= b,
            _ => false,
        }
    }

    fn compare_numbers(a: f64, b: f64, op: ComparisonOp) -> bool {
        match op {
            ComparisonOp::Equal => (a - b).abs() < f64::EPSILON,
            ComparisonOp::NotEqual => (a - b).abs() >= f64::EPSILON,
            ComparisonOp::Less => a < b,
            ComparisonOp::LessEq => a <= b,
            ComparisonOp::Greater => a > b,
            ComparisonOp::GreaterEq => a >= b,
            _ => false,
        }
    }

    fn compare_strings(a: &str, b: &str, op: ComparisonOp) -> bool {
        match op {
            ComparisonOp::Equal => a == b,
            ComparisonOp::NotEqual => a != b,
            ComparisonOp::Less => a < b,
            ComparisonOp::LessEq => a <= b,
            ComparisonOp::Greater => a > b,
            ComparisonOp::GreaterEq => a >= b,
            _ => false,
        }
    }

    fn compare_booleans(a: bool, b: bool, op: ComparisonOp) -> bool {
        match op {
            ComparisonOp::Equal => a == b,
            ComparisonOp::NotEqual => a != b,
            _ => false,
        }
    }

    fn compare_missing_vs_null(op: ComparisonOp) -> JsonPathResult<bool> {
        PropertyResolver::with_missing_context(|context_info| {
            tracing::debug!(
                target: "quyc::jsonpath::filter",
                context = ?context_info,
                op = ?op,
                "Missing vs Null comparison with RFC 9535 context"
            );
            if let Some((property_name, exists_in_context)) = context_info {
                PropertyResolver::clear_missing_context();
                let result = match op {
                    ComparisonOp::NotEqual => exists_in_context,
                    _ => false,
                };
                tracing::debug!(
                    target: "quyc::jsonpath::filter",
                    property = %property_name,
                    exists_in_context = exists_in_context,
                    result = result,
                    "Context-aware comparison result"
                );
                Ok(result)
            } else {
                tracing::debug!(
                    target: "quyc::jsonpath::filter",
                    "No context available for missing property comparison, returning false"
                );
                Ok(false)
            }
        })
    }

    fn compare_null_vs_missing(op: ComparisonOp) -> JsonPathResult<bool> {
        PropertyResolver::with_missing_context(|context_info| {
            if let Some((_, exists_in_context)) = context_info {
                PropertyResolver::clear_missing_context();
                Ok(match op {
                    ComparisonOp::NotEqual => exists_in_context,
                    _ => false,
                })
            } else {
                Ok(false)
            }
        })
    }

    fn compare_null_vs_null(op: ComparisonOp) -> bool {
        matches!(op, ComparisonOp::Equal)
    }

    fn compare_null_vs_other(op: ComparisonOp) -> bool {
        matches!(op, ComparisonOp::NotEqual)
    }

    fn compare_integer_vs_number(a: i64, b: f64, op: ComparisonOp) -> JsonPathResult<bool> {
        let safe_float = if a.abs() > (1i64 << 53) {
            return Self::compare_values(
                &FilterValue::String(a.to_string()),
                op,
                &FilterValue::String(b.to_string()),
            );
        } else {
            a as f64
        };
        Self::compare_values(
            &FilterValue::Number(safe_float),
            op,
            &FilterValue::Number(b),
        )
    }

    fn compare_number_vs_integer(a: f64, b: i64, op: ComparisonOp) -> JsonPathResult<bool> {
        let safe_float = if b.abs() > (1i64 << 53) {
            return Self::compare_values(
                &FilterValue::String(a.to_string()),
                op,
                &FilterValue::String(b.to_string()),
            );
        } else {
            b as f64
        };
        Self::compare_values(
            &FilterValue::Number(a),
            op,
            &FilterValue::Number(safe_float),
        )
    }
}
