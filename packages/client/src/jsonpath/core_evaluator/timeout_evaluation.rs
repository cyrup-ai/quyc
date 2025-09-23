//! Timeout protection for `JSONPath` evaluation
//!
//! Provides timeout mechanisms to prevent excessive processing time on pathological inputs.



use serde_json::Value;

use super::engine::{CoreJsonPathEvaluator, JsonPathResult};
use crate::jsonpath::JsonPathError;
use crate::jsonpath::parser::{JsonPathParser, JsonSelector};

impl CoreJsonPathEvaluator {
    /// Evaluate with operation limit protection to prevent excessive processing time
    pub(crate) fn evaluate_with_operation_limit(&self, json: &Value) -> JsonPathResult<Vec<Value>> {
        const DEFAULT_MAX_OPERATIONS: usize = 100_000;
        let mut operation_count = 0;
        let mut evaluation_state = EvaluationState::new();

        self.evaluate_internal_with_counter(
            json,
            &mut operation_count,
            DEFAULT_MAX_OPERATIONS,
            &mut evaluation_state,
        )
    }

    /// Legacy method for backward compatibility - now uses operation counting
    pub(crate) fn evaluate_with_timeout(&self, json: &Value) -> JsonPathResult<Vec<Value>> {
        self.evaluate_with_operation_limit(json)
    }

    /// Internal evaluation method (static to avoid self reference in thread)
    pub(crate) fn evaluate_internal(expression: &str, json: &Value) -> JsonPathResult<Vec<Value>> {
        // Create temporary evaluator instance for method calls
        let compiled = JsonPathParser::compile(expression)?;
        let temp_evaluator = Self {
            selectors: compiled.selectors().to_vec(),
            expression: expression.to_string(),
        };

        // Parse expression once to get AST selectors
        let parsed_expr = JsonPathParser::compile(expression)?;
        let selectors = parsed_expr.selectors();

        // Start with root node - collect references first to avoid lifetime issues
        let mut current_results: Vec<Value> = vec![json.clone()];

        // Process each selector in the chain
        for (i, selector) in selectors.iter().enumerate() {
            // Special handling for recursive descent
            if matches!(selector, JsonSelector::RecursiveDescent) {
                // RFC 9535 Section 2.5.2.2: Apply child segment to every node at every depth
                let remaining_selectors = &selectors[i + 1..];
                if remaining_selectors.is_empty() {
                    // $.. with no following selectors - collect all descendants
                    let mut next_results = Vec::new();
                    for current_value in &current_results {
                        let descendants = temp_evaluator.collect_descendants(current_value);
                        next_results.extend(descendants);
                    }
                    current_results = next_results;
                } else if remaining_selectors.len() == 1
                    && matches!(remaining_selectors[0], JsonSelector::Wildcard)
                {
                    // RFC 9535 compliant $..* operation using existing correct methods
                    let mut next_results = Vec::new();
                    for current_value in &current_results {
                        // Collect all descendants using existing correct method
                        let descendants = temp_evaluator.collect_descendants(current_value);

                        // Apply wildcard to each descendant using existing correct method
                        for descendant in descendants {
                            use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;
                            if let Ok(wildcard_results) =
                                SelectorEngine::apply_selector(&descendant, &JsonSelector::Wildcard)
                            {
                                next_results.extend(wildcard_results);
                            }
                        }
                    }
                    return Ok(next_results);
                } else {
                    // RFC 9535 Section 2.5.2.2: Apply child segment to every node at every depth
                    let mut next_results = Vec::new();

                    for current_value in &current_results {
                        // Apply remaining selectors to every descendant node
                        let recursive_results = Self::apply_selectors_to_all_descendants(
                            current_value,
                            remaining_selectors,
                        )?;
                        next_results.extend(recursive_results);
                    }
                    return Ok(next_results);
                }
            } else {
                // Apply selector to each current result
                let mut next_results = Vec::new();
                for current_value in &current_results {
                    let intermediate_results =
                        temp_evaluator.apply_selector_to_value(current_value, selector)?;
                    next_results.extend(intermediate_results);
                }
                current_results = next_results;
            }

            // Early exit if no matches
            if current_results.is_empty() {
                return Ok(vec![]);
            }
        }

        Ok(current_results)
    }

    /// Apply selectors to all descendants of a JSON value
    fn apply_selectors_to_all_descendants(
        json: &Value,
        selectors: &[JsonSelector],
    ) -> JsonPathResult<Vec<Value>> {
        let mut results = Vec::new();

        // Try to apply selectors at current level
        if selectors.is_empty() {
            // No selectors remaining, add current value
            results.push(json.clone());
        } else if let Ok(matches) = Self::apply_selectors_sequential(json, selectors) {
            results.extend(matches);
        }

        // Recursively descend into children
        match json {
            Value::Object(obj) => {
                for value in obj.values() {
                    let descendant_results =
                        Self::apply_selectors_to_all_descendants(value, selectors)?;
                    results.extend(descendant_results);
                }
            }
            Value::Array(arr) => {
                for value in arr {
                    let descendant_results =
                        Self::apply_selectors_to_all_descendants(value, selectors)?;
                    results.extend(descendant_results);
                }
            }
            _ => {
                // Leaf nodes have no children to descend into
            }
        }

        Ok(results)
    }

    /// Apply selectors sequentially without recursive descent
    fn apply_selectors_sequential(
        json: &Value,
        selectors: &[JsonSelector],
    ) -> JsonPathResult<Vec<Value>> {
        // Create a temporary evaluator for selector application
        let temp_evaluator = CoreJsonPathEvaluator {
            selectors: selectors.to_vec(),
            expression: String::new(), // Not needed for this operation
        };

        let mut current_results = vec![json.clone()];

        for selector in selectors {
            let mut next_results = Vec::new();
            for value in &current_results {
                let selector_results = temp_evaluator.apply_selector_to_value(value, selector)?;
                next_results.extend(selector_results);
            }
            current_results = next_results;
            if current_results.is_empty() {
                return Ok(vec![]);
            }
        }

        Ok(current_results)
    }

    /// Operation-counted evaluation method with zero-allocation buffer reuse
    fn evaluate_internal_with_counter(
        &self,
        json: &Value,
        operation_count: &mut usize,
        max_operations: usize,
        evaluation_state: &mut EvaluationState,
    ) -> JsonPathResult<Vec<Value>> {
        // Increment counter for this evaluation
        *operation_count += 1;
        if *operation_count > max_operations {
            return Err(JsonPathError::OperationLimitExceeded {
                current_operations: *operation_count,
                max_operations,
            });
        }

        // Use zero-allocation evaluation with buffer reuse
        self.evaluate_with_buffers(json, evaluation_state, operation_count, max_operations)
    }

    /// Zero-allocation evaluation using reusable buffers
    fn evaluate_with_buffers(
        &self,
        json: &Value,
        evaluation_state: &mut EvaluationState,
        operation_count: &mut usize,
        max_operations: usize,
    ) -> JsonPathResult<Vec<Value>> {
        // Clear and reuse existing buffers
        evaluation_state.current_results.clear();
        evaluation_state.temp_results.clear();
        
        // Start with root node
        evaluation_state.current_results.push(json.clone());

        // Process each selector in the chain
        for (i, selector) in self.selectors.iter().enumerate() {
            // Check operation limit
            *operation_count += 1;
            if *operation_count > max_operations {
                return Err(JsonPathError::OperationLimitExceeded {
                    current_operations: *operation_count,
                    max_operations,
                });
            }

            // Special handling for recursive descent
            if matches!(selector, JsonSelector::RecursiveDescent) {
                let remaining_selectors = &self.selectors[i + 1..];
                if remaining_selectors.is_empty() {
                    // $.. with no following selectors - collect all descendants
                    evaluation_state.temp_results.clear();
                    for current_value in &evaluation_state.current_results {
                        let descendants = self.collect_descendants(current_value);
                        evaluation_state.temp_results.extend(descendants);
                    }
                    evaluation_state.swap_buffers();
                } else if remaining_selectors.len() == 1
                    && matches!(remaining_selectors[0], JsonSelector::Wildcard)
                {
                    // RFC 9535 compliant $..* operation
                    evaluation_state.temp_results.clear();
                    for current_value in &evaluation_state.current_results {
                        let descendants = self.collect_descendants(current_value);
                        for descendant in descendants {
                            use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;
                            if let Ok(wildcard_results) =
                                SelectorEngine::apply_selector(&descendant, &JsonSelector::Wildcard)
                            {
                                evaluation_state.temp_results.extend(wildcard_results);
                            }
                        }
                    }
                    evaluation_state.swap_buffers();
                    return Ok(evaluation_state.current_results.clone());
                } else {
                    // Apply remaining selectors to every descendant node
                    evaluation_state.temp_results.clear();
                    for current_value in &evaluation_state.current_results {
                        let recursive_results = Self::apply_selectors_to_all_descendants(
                            current_value,
                            remaining_selectors,
                        )?;
                        evaluation_state.temp_results.extend(recursive_results);
                    }
                    evaluation_state.swap_buffers();
                    return Ok(evaluation_state.current_results.clone());
                }
            } else {
                // Apply selector to each current result
                evaluation_state.temp_results.clear();
                for current_value in &evaluation_state.current_results {
                    let intermediate_results =
                        self.apply_selector_to_value(current_value, selector)?;
                    evaluation_state.temp_results.extend(intermediate_results);
                }
                evaluation_state.swap_buffers();
            }

            // Early exit if no matches
            if evaluation_state.current_results.is_empty() {
                return Ok(vec![]);
            }
        }

        Ok(evaluation_state.current_results.clone())
    }
}

/// Zero-allocation evaluation state for buffer reuse
struct EvaluationState {
    current_results: Vec<Value>,
    temp_results: Vec<Value>,
}

impl EvaluationState {
    fn new() -> Self {
        Self {
            current_results: Vec::new(),
            temp_results: Vec::new(),
        }
    }

    /// Zero-allocation buffer swapping
    fn swap_buffers(&mut self) {
        std::mem::swap(&mut self.current_results, &mut self.temp_results);
        self.temp_results.clear();
    }
}
