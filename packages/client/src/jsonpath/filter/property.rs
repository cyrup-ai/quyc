//! Property access and resolution for filter expressions
//!
//! Handles property path traversal, existence checking, and value conversion
//! with support for RFC 9535 missing vs null semantics.

use std::cell::RefCell;
use std::collections::HashSet;

use super::utils::FilterUtils;
use crate::jsonpath::error::JsonPathResult;
use crate::jsonpath::parser::FilterValue;

// Shared thread-local storage for missing property context
thread_local! {
    pub static MISSING_PROPERTY_CONTEXT: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
}

/// Property resolution utilities
pub struct PropertyResolver;

impl PropertyResolver {
    /// Check if property path exists and is truthy in filter context
    /// This is the correct semantics for [?@.property] filters
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Property path traversal fails on non-object intermediate values
    /// - Invalid property names are encountered during path resolution
    /// - JSON structure is malformed or incompatible with property access
    #[inline]
    pub fn property_exists_and_truthy(
        context: &serde_json::Value,
        path: &[String],
    ) -> JsonPathResult<bool> {
        tracing::debug!(
            target: "quyc::jsonpath::filter",
            context = %serde_json::to_string(context).unwrap_or("invalid".to_string()),
            path = ?path,
            "property_exists_and_truthy called"
        );
        let mut current = context;

        for property in path {
            tracing::trace!(
                target: "quyc::jsonpath::filter",
                property = %property,
                current = %serde_json::to_string(current).unwrap_or("invalid".to_string()),
                "Checking property in current context"
            );
            if let Some(obj) = current.as_object() {
                if let Some(value) = obj.get(property) {
                    tracing::trace!(
                        target: "quyc::jsonpath::filter",
                        property = %property,
                        value = %serde_json::to_string(value).unwrap_or("invalid".to_string()),
                        "Found property"
                    );
                    current = value;
                } else {
                    // Property doesn't exist - return false
                    tracing::debug!(
                        target: "quyc::jsonpath::filter",
                        property = %property,
                        "Property does not exist, returning false"
                    );
                    return Ok(false);
                }
            } else {
                // Current value is not an object - can't access properties
                tracing::debug!(
                    target: "quyc::jsonpath::filter",
                    "Current value is not an object, returning false"
                );
                return Ok(false);
            }
        }

        // Property exists - check if it's truthy
        let result = FilterUtils::is_truthy(&Self::json_value_to_filter_value(current));
        tracing::debug!(
            target: "quyc::jsonpath::filter",
            result = result,
            "Property path exists, evaluated truthiness"
        );
        Ok(result)
    }

    /// Resolve property path with context about which properties exist
    /// Resolve property path with context awareness for filter evaluation
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Property path resolution fails due to invalid intermediate values
    /// - Property names are not found or are incompatible with context
    /// - Filter value conversion encounters type or validation errors
    #[inline]
    pub fn resolve_property_path_with_context(
        context: &serde_json::Value,
        path: &[String],
        existing_properties: &HashSet<String>,
    ) -> JsonPathResult<FilterValue> {
        let mut current = context;

        for (i, property) in path.iter().enumerate() {
            if let Some(obj) = current.as_object() {
                if let Some(value) = obj.get(property) {
                    current = value;
                } else {
                    // RFC 9535: Missing properties are distinct from null values
                    // For top-level properties, we need to consider context
                    if i == 0 && !path.is_empty() {
                        let exists_in_context = existing_properties.contains(property);
                        tracing::debug!(
                            target: "quyc::jsonpath::filter",
                            property = %property,
                            exists_in_context = exists_in_context,
                            "Property is missing, storing context for RFC 9535 semantics"
                        );
                        // Store property name for context-aware comparison
                        MISSING_PROPERTY_CONTEXT.with(|ctx| {
                            *ctx.borrow_mut() = Some((property.clone(), exists_in_context));
                        });
                    }
                    return Ok(FilterValue::Missing);
                }
            } else {
                return Ok(FilterValue::Missing);
            }
        }

        Ok(Self::json_value_to_filter_value(current))
    }

    /// Enhanced current node property resolution with array/object support
    /// Handles complex patterns like @.nested.array[0].property
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if array index conversion fails or path resolution encounters invalid structure.
    ///
    /// # Panics
    ///
    /// May panic if array index conversion succeeds but the resolved index is invalid during array access.
    #[inline]
    pub fn resolve_current_node_path(
        context: &serde_json::Value,
        path: &[String],
        array_indices: &[Option<i64>], // For @.array[0].property patterns
    ) -> JsonPathResult<FilterValue> {
        let mut current = context;

        for (i, property) in path.iter().enumerate() {
            if let Some(obj) = current.as_object() {
                if let Some(value) = obj.get(property) {
                    current = value;

                    // Handle array indexing: @.items[0]
                    if let Some(Some(index)) = array_indices.get(i)
                        && let serde_json::Value::Array(arr) = current {
                            let resolved_index = if *index < 0 {
                                i64::try_from(arr.len()).unwrap_or(i64::MAX) + index
                            } else {
                                *index
                            };

                            if resolved_index >= 0 
                                && usize::try_from(resolved_index).is_ok_and(|idx| idx < arr.len()) {
                                current = &arr[usize::try_from(resolved_index).unwrap()];
                            } else {
                                return Ok(FilterValue::Missing);
                            }
                        }
                } else {
                    return Ok(FilterValue::Missing);
                }
            } else {
                return Ok(FilterValue::Missing);
            }
        }

        Ok(Self::json_value_to_filter_value(current))
    }

    /// Convert `serde_json::Value` to `FilterValue`
    #[inline]
    #[must_use]
    pub fn json_value_to_filter_value(value: &serde_json::Value) -> FilterValue {
        match value {
            serde_json::Value::Null => FilterValue::Null,
            serde_json::Value::Bool(b) => FilterValue::Boolean(*b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    FilterValue::Integer(i)
                } else if let Some(f) = n.as_f64() {
                    FilterValue::Number(f)
                } else {
                    FilterValue::Null
                }
            }
            serde_json::Value::String(s) => FilterValue::String(s.clone()),
            // Arrays and objects should not convert to null - they're distinct values
            // For comparison purposes, we'll handle them specially in compare_values
            serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
                FilterValue::Boolean(true)
            } // Arrays and objects are truthy
        }
    }

    /// Access the missing property context for comparison operations
    pub fn with_missing_context<T>(f: impl FnOnce(Option<(String, bool)>) -> T) -> T {
        MISSING_PROPERTY_CONTEXT.with(|ctx| {
            let context_info = ctx.borrow().clone();
            f(context_info)
        })
    }

    /// Clear the missing property context after use
    pub fn clear_missing_context() {
        MISSING_PROPERTY_CONTEXT.with(|ctx| {
            *ctx.borrow_mut() = None;
        });
    }
}
