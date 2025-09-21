//! Descendant collection operations for `JSONPath` evaluation
//!
//! Contains methods for collecting all descendants and applying selectors recursively.

use serde_json::Value;

use super::engine::{CoreJsonPathEvaluator, JsonPathResult};
use super::recursive_descent::RecursiveDescentProcessor;
use crate::jsonpath::parser::JsonSelector;
use crate::jsonpath::error::JsonPathError;

impl CoreJsonPathEvaluator {
    /// Collect all descendant values from a JSON structure
    #[must_use] 
    pub fn collect_descendants(&self, json: &Value) -> Vec<Value> {
        let mut descendants = Vec::new();
        self.collect_descendants_impl(json, &mut descendants);
        descendants
    }

    /// Protected descendant collection with cycle detection
    fn collect_descendants_impl_with_processor(
        &self, 
        json: &Value, 
        descendants: &mut Vec<Value>,
        processor: &mut RecursiveDescentProcessor
    ) -> Result<(), JsonPathError> {
        // Check recursion depth limit
        if processor.recursion_depth > processor.max_depth {
            return Err(JsonPathError::recursion_limit_exceeded(
                processor.recursion_depth,
                processor.max_depth,
            ));
        }

        // Check for cycles if cycle detection is enabled
        if processor.cycle_detection_enabled {
            let value_hash = processor.calculate_value_hash(json);
            if processor.visited_objects.contains(&value_hash) {
                return Ok(());  // Skip cycles
            }
            processor.visited_objects.insert(value_hash);
        }

        // Add the current value
        descendants.push(json.clone());

        // Increment depth for children
        processor.recursion_depth += 1;

        // Recurse into children
        match json {
            Value::Object(obj) => {
                for value in obj.values() {
                    self.collect_descendants_impl_with_processor(value, descendants, processor)?;
                }
            }
            Value::Array(arr) => {
                for value in arr {
                    self.collect_descendants_impl_with_processor(value, descendants, processor)?;
                }
            }
            _ => {
                // Leaf values have no descendants beyond themselves
            }
        }

        // Decrement depth when returning
        processor.recursion_depth -= 1;

        // Remove from visited set when backtracking (to allow revisiting in different branches)
        if processor.cycle_detection_enabled {
            let value_hash = processor.calculate_value_hash(json);
            processor.visited_objects.remove(&value_hash);
        }

        Ok(())
    }

    /// Original descendant collection implementation
    #[allow(clippy::only_used_in_recursion)]
    fn collect_descendants_impl(&self, json: &Value, descendants: &mut Vec<Value>) {
        // Add the current value
        descendants.push(json.clone());

        // Recurse into children
        match json {
            Value::Object(obj) => {
                for value in obj.values() {
                    self.collect_descendants_impl(value, descendants);
                }
            }
            Value::Array(arr) => {
                for value in arr {
                    self.collect_descendants_impl(value, descendants);
                }
            }
            _ => {
                // Leaf values have no descendants beyond themselves
            }
        }
    }

    /// Collect descendants with cycle detection (new protected version)
    #[must_use] 
    pub fn collect_descendants_with_cycle_detection(&self, json: &Value) -> Vec<Value> {
        let mut descendants = Vec::new();
        let mut processor = RecursiveDescentProcessor::new()
            .with_cycle_detection()
            .with_max_depth(1000);
        
        if let Err(e) = self.collect_descendants_impl_with_processor(json, &mut descendants, &mut processor) {
            log::error!("Error collecting descendants with cycle detection: {}", e);
            // Fallback to basic collection on error
            self.collect_descendants_impl(json, &mut descendants);
        }
        descendants
    }

    /// Apply a selector to all descendants of a value
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Selector application fails on any descendant value
    /// - Memory limits are exceeded while collecting descendants
    /// - Invalid selector operations are encountered
    pub fn apply_selector_to_descendants(
        &self,
        json: &Value,
        selector: &JsonSelector,
    ) -> JsonPathResult<Vec<Value>> {
        let descendants = self.collect_descendants(json);
        let mut results = Vec::new();

        for descendant in descendants {
            let mut selector_results = self.apply_selector_to_value(&descendant, selector)?;
            results.append(&mut selector_results);
        }

        Ok(results)
    }

    /// Apply multiple selectors recursively to descendants
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Any selector application fails during recursive evaluation
    /// - Memory limits are exceeded while processing selector chains
    /// - Invalid selector sequences are encountered
    pub fn apply_selectors_recursively(
        &self,
        json: &Value,
        selectors: &[JsonSelector],
    ) -> JsonPathResult<Vec<Value>> {
        if selectors.is_empty() {
            return Ok(vec![json.clone()]);
        }

        let mut current_values = vec![json.clone()];

        for selector in selectors {
            let mut next_values = Vec::new();

            for value in current_values {
                let mut selector_results = self.apply_selector_to_value(&value, selector)?;
                next_values.append(&mut selector_results);
            }

            current_values = next_values;
        }

        Ok(current_values)
    }
}
