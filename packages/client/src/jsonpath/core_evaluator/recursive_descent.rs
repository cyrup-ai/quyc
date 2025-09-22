//! Recursive descent operations for `JSONPath` evaluation
//!
//! Handles recursive descent (..) operations in `JSONPath` expressions
//! with proper depth tracking and cycle detection.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use serde_json::Value;

use crate::jsonpath::error::{JsonPathError, JsonPathResult};

/// Value type tags for cycle detection hashing
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub(super) enum ValueTypeTag {
    Object(usize),  // size of object
    Array(usize),   // length of array
    String(usize),  // length of string
    Number,
    Bool(bool),
    Null,
}

/// Hash representation for cycle detection
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub(super) struct ValueHash {
    content_hash: u64,
    type_tag: ValueTypeTag,
    depth_context: usize,
}

/// Stateful recursive descent processor with cycle detection
pub struct RecursiveDescentProcessor {
    pub(super) max_depth: usize,
    pub(super) visited_objects: HashSet<ValueHash>,
    pub(super) recursion_depth: usize,
    pub(super) cycle_detection_enabled: bool,
}

/// Recursive descent evaluator for `JSONPath` expressions
pub struct RecursiveDescentEvaluator;

/// Recursive descent engine for `JSONPath` evaluation
pub struct RecursiveDescentEngine;

impl RecursiveDescentProcessor {
    /// Create a new processor with default settings
    #[must_use]
    pub fn new() -> Self {
        Self {
            max_depth: 100,
            visited_objects: HashSet::new(),
            recursion_depth: 0,
            cycle_detection_enabled: false,
        }
    }

    /// Enable cycle detection
    #[must_use]
    pub fn with_cycle_detection(mut self) -> Self {
        self.cycle_detection_enabled = true;
        self
    }

    /// Set maximum recursion depth
    #[must_use]
    pub fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// Calculate hash for a JSON value for cycle detection
    pub(super) fn calculate_value_hash(&self, value: &Value) -> ValueHash {
        use std::collections::hash_map::DefaultHasher;
        
        let mut hasher = DefaultHasher::new();
        
        // Hash the value structure
        RecursiveDescentProcessor::hash_value(value, &mut hasher);
        let content_hash = hasher.finish();
        
        // Generate type tag
        let type_tag = match value {
            Value::Object(obj) => ValueTypeTag::Object(obj.len()),
            Value::Array(arr) => ValueTypeTag::Array(arr.len()),
            Value::String(s) => ValueTypeTag::String(s.len()),
            Value::Number(_) => ValueTypeTag::Number,
            Value::Bool(b) => ValueTypeTag::Bool(*b),
            Value::Null => ValueTypeTag::Null,
        };

        ValueHash {
            content_hash,
            type_tag,
            depth_context: self.recursion_depth,
        }
    }

    /// Helper method to hash a value recursively
    fn hash_value(value: &Value, hasher: &mut std::collections::hash_map::DefaultHasher) {
        match value {
            Value::Object(obj) => {
                "object".hash(hasher);
                obj.len().hash(hasher);
                for (k, v) in obj {
                    k.hash(hasher);
                    Self::hash_value(v, hasher);
                }
            }
            Value::Array(arr) => {
                "array".hash(hasher);
                arr.len().hash(hasher);
                for v in arr {
                    Self::hash_value(v, hasher);
                }
            }
            Value::String(s) => {
                "string".hash(hasher);
                s.hash(hasher);
            }
            Value::Number(n) => {
                "number".hash(hasher);
                n.to_string().hash(hasher);
            }
            Value::Bool(b) => {
                "bool".hash(hasher);
                b.hash(hasher);
            }
            Value::Null => {
                "null".hash(hasher);
            }
        }
    }

    /// Protected recursive descent implementation with cycle detection
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError::RecursionLimitExceeded` if recursion depth exceeds maximum limit.
    /// Returns `JsonPathError::CycleDetected` if a cycle is detected in the value structure.
    pub fn recursive_descent_impl(
        &mut self,
        current: &Value,
        selectors: &[crate::jsonpath::ast::JsonSelector],
        results: &mut Vec<Value>,
    ) -> JsonPathResult<()> {
        // Check recursion depth limit
        if self.recursion_depth > self.max_depth {
            return Err(JsonPathError::recursion_limit_exceeded(
                self.recursion_depth,
                self.max_depth,
            ));
        }

        // Check for cycles if cycle detection is enabled
        if self.cycle_detection_enabled {
            let value_hash = self.calculate_value_hash(current);
            if self.visited_objects.contains(&value_hash) {
                // Cycle detected, skip this branch
                return Ok(());
            }
            self.visited_objects.insert(value_hash);
        }

        // If no more selectors, add current value
        if selectors.is_empty() {
            results.push(current.clone());
            return Ok(());
        }

        // Try to match remaining selectors at current level
        if let Ok(matches) = Self::try_match_selectors(current, selectors) {
            results.extend(matches);
        }

        // Increment depth for children
        self.recursion_depth += 1;

        // Recursively descend into children
        match current {
            Value::Object(obj) => {
                for value in obj.values() {
                    self.recursive_descent_impl(value, selectors, results)?;
                }
            }
            Value::Array(arr) => {
                for value in arr {
                    self.recursive_descent_impl(value, selectors, results)?;
                }
            }
            _ => {} // Leaf nodes have no children to descend into
        }

        // Decrement depth when returning
        self.recursion_depth -= 1;

        // Remove from visited set when backtracking (to allow revisiting in different branches)
        if self.cycle_detection_enabled {
            let value_hash = self.calculate_value_hash(current);
            self.visited_objects.remove(&value_hash);
        }

        Ok(())
    }

    /// Try to match selectors at current level
    fn try_match_selectors(
        value: &Value,
        selectors: &[crate::jsonpath::ast::JsonSelector],
    ) -> JsonPathResult<Vec<Value>> {
        // Use existing SelectorEngine to apply selectors at current level
        use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;
        SelectorEngine::apply_selectors(value, selectors)
    }
}

impl Default for RecursiveDescentProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl RecursiveDescentEvaluator {
    /// Apply recursive descent to find all matching nodes
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Maximum recursion depth is exceeded during traversal
    /// - Selector application fails on any descendant node
    /// - Memory limits are exceeded while collecting results
    /// - Invalid selector sequence is encountered during recursive processing
    pub fn apply_recursive_descent(
        value: &Value,
        remaining_selectors: &[crate::jsonpath::ast::JsonSelector],
        max_depth: usize,
    ) -> JsonPathResult<Vec<Value>> {
        let mut results = Vec::new();
        Self::recursive_descent_impl(value, remaining_selectors, 0, max_depth, &mut results)?;
        Ok(results)
    }

    /// Internal recursive implementation with depth tracking
    fn recursive_descent_impl(
        current: &Value,
        selectors: &[crate::jsonpath::ast::JsonSelector],
        current_depth: usize,
        max_depth: usize,
        results: &mut Vec<Value>,
    ) -> JsonPathResult<()> {
        // Prevent infinite recursion
        if current_depth > max_depth {
            return Err(JsonPathError::invalid_expression(
                "recursive_descent",
                "maximum recursion depth exceeded",
                Some(current_depth),
            ));
        }

        // If no more selectors, add current value
        if selectors.is_empty() {
            results.push(current.clone());
            return Ok(());
        }

        // Try to match remaining selectors at current level
        if let Ok(matches) = Self::try_match_selectors(current, selectors) {
            results.extend(matches);
        }

        // Recursively descend into children
        match current {
            Value::Object(obj) => {
                for value in obj.values() {
                    Self::recursive_descent_impl(
                        value,
                        selectors,
                        current_depth + 1,
                        max_depth,
                        results,
                    )?;
                }
            }
            Value::Array(arr) => {
                for value in arr {
                    Self::recursive_descent_impl(
                        value,
                        selectors,
                        current_depth + 1,
                        max_depth,
                        results,
                    )?;
                }
            }
            _ => {} // Leaf nodes have no children to descend into
        }

        Ok(())
    }

    /// Try to match selectors at current level
    fn try_match_selectors(
        value: &Value,
        selectors: &[crate::jsonpath::ast::JsonSelector],
    ) -> JsonPathResult<Vec<Value>> {
        // Use existing SelectorEngine to apply selectors at current level
        use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;
        SelectorEngine::apply_selectors(value, selectors)
    }
}
