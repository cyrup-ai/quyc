//! Core evaluation engine for `JSONPath` expressions
//!
//! Handles the main evaluation logic including recursive descent processing
//! and selector application with RFC 9535 compliance.

use serde_json::Value;

use super::core_types::{CoreJsonPathEvaluator, JsonPathResult};
use super::descendant_operations::DescendantOperations;
use crate::jsonpath::parser::{JsonPathParser, JsonSelector};

/// Main evaluation engine for `JSONPath` expressions
pub struct EvaluationEngine;

impl EvaluationEngine {
    /// Evaluate `JSONPath` expression against JSON value using AST-based evaluation
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Expression compilation fails during evaluation
    /// - Selector operations fail on any node during traversal
    /// - Memory limits are exceeded during evaluation
    /// - Recursive descent operations encounter invalid structures
    pub fn evaluate_expression(
        evaluator: &CoreJsonPathEvaluator,
        json: &Value,
    ) -> JsonPathResult<Vec<Value>> {
        // Parse expression once to get AST selectors
        let parsed_expr = JsonPathParser::compile(evaluator.expression())?;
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
                        DescendantOperations::collect_all_descendants_owned(
                            current_value,
                            &mut next_results,
                        );
                    }
                    current_results = next_results;
                } else if remaining_selectors.len() == 1
                    && matches!(remaining_selectors[0], JsonSelector::Wildcard)
                {
                    // RFC 9535 compliant $..* operation using existing correct methods
                    let mut next_results = Vec::new();
                    for current_value in &current_results {
                        // Collect all descendants using existing correct method
                        let mut descendants = Vec::new();
                        DescendantOperations::collect_all_descendants_owned(
                            current_value,
                            &mut descendants,
                        );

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
                        // Apply child segment to every descendant node
                        DescendantOperations::apply_descendant_segment_recursive(
                            current_value,
                            remaining_selectors,
                            &mut next_results,
                        )?;
                    }
                    return Ok(next_results);
                }
            } else {
                // Apply selector to each current result
                let mut next_results = Vec::new();
                for current_value in &current_results {
                    let intermediate_results =
                        Self::apply_selector_to_value(current_value, selector)?;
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

    /// Apply a single selector to a JSON value
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Selector application fails on the value
    /// - Invalid selector type is encountered
    /// - Memory limits are exceeded during processing
    pub fn apply_selector_to_value(
        value: &Value,
        selector: &JsonSelector,
    ) -> JsonPathResult<Vec<Value>> {
        use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;
        SelectorEngine::apply_selector(value, selector)
    }

    /// Evaluate multiple expressions in sequence
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Any expression fails to compile or evaluate
    /// - JSON value causes evaluation failures
    /// - Memory limits are exceeded during processing
    pub fn evaluate_multiple(
        expressions: &[&str],
        json: &Value,
    ) -> JsonPathResult<Vec<Vec<Value>>> {
        let mut results = Vec::new();

        for expression in expressions {
            let evaluator = CoreJsonPathEvaluator::new(expression)?;
            let result = Self::evaluate_expression(&evaluator, json)?;
            results.push(result);
        }

        Ok(results)
    }

    /// Check if evaluation would be expensive
    #[must_use]
    pub fn is_expensive_evaluation(selectors: &[JsonSelector]) -> bool {
        use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;

        selectors.iter().any(SelectorEngine::is_expensive_selector)
    }

    /// Estimate total evaluation complexity
    #[must_use]
    pub fn estimate_evaluation_complexity(selectors: &[JsonSelector]) -> u32 {
        use crate::jsonpath::core_evaluator::selector_engine::SelectorEngine;

        selectors
            .iter()
            .map(SelectorEngine::selector_complexity)
            .sum()
    }
}
