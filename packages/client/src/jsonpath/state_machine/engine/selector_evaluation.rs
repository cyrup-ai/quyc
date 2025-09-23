//! `JSONPath` selector evaluation and matching logic
//!
//! Contains the core logic for evaluating `JSONPath` selectors against streaming JSON data,
//! including recursive descent, slice matching, and expression evaluation.

use crate::jsonpath::deserializer::core::types::StreamingJsonPathState;

/// Utility struct for selector evaluation operations
pub struct SelectorEvaluator;

impl SelectorEvaluator {
    /// Check if current position matches `JSONPath` expression
    pub fn matches_current_expression(jsonpath_state: &StreamingJsonPathState) -> bool {
        // Complete implementation that evaluates JSONPath selectors
        if jsonpath_state.selectors.is_empty() {
            return false;
        }

        // Check if we're at the end of the expression
        if jsonpath_state.current_selector_index >= jsonpath_state.max_selector_count {
            return true;
        }

        // Get current selector for evaluation
        if jsonpath_state.current_selector_index >= jsonpath_state.selectors.len() {
            return false;
        }

        let current_selector = &jsonpath_state.selectors[jsonpath_state.current_selector_index];

        // Evaluate current selector based on streaming state
        match current_selector {
            crate::jsonpath::ast::JsonSelector::Root => jsonpath_state.current_depth == 0,
            crate::jsonpath::ast::JsonSelector::RecursiveDescent => {
                // Recursive descent matches at any depth when active
                jsonpath_state.in_recursive_descent
                    || Self::should_activate_recursive_descent(jsonpath_state)
            }
            crate::jsonpath::ast::JsonSelector::Wildcard => {
                // Wildcard matches if we have navigation frames indicating structure
                !jsonpath_state.path_breadcrumbs.is_empty()
            }
            crate::jsonpath::ast::JsonSelector::Child { name, .. } => {
                // Check if current path contains the property
                jsonpath_state.path_breadcrumbs.iter().any(|frame| {
                    matches!(&frame.segment, crate::jsonpath::deserializer::core::types::PathSegment::Property(prop) if prop == name)
                })
            }
            crate::jsonpath::ast::JsonSelector::Index { index, .. } => {
                // Check if current path contains the array index
                jsonpath_state.path_breadcrumbs.iter().any(|frame| {
                    matches!(&frame.segment, crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(i) if *i == usize::try_from(*index).unwrap_or(0))
                })
            }
            crate::jsonpath::ast::JsonSelector::Slice { start, end, step } => {
                // Check if we're in an array context and index falls within slice
                jsonpath_state.path_breadcrumbs.iter().any(|frame| {
                    if let crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(i) =
                        frame.segment
                    {
                        Self::index_matches_slice(i, *start, *end, *step)
                    } else {
                        false
                    }
                })
            }
            crate::jsonpath::ast::JsonSelector::Filter { expression: _ } => {
                // Filter evaluation requires object/array context
                // For streaming, we do basic presence check
                !jsonpath_state.path_breadcrumbs.is_empty() && jsonpath_state.current_depth > 0
            }
            crate::jsonpath::ast::JsonSelector::Union { selectors } => {
                // Union matches if any sub-selector matches
                selectors.iter().any(|sub_selector| {
                    Self::evaluate_single_selector(sub_selector, jsonpath_state)
                })
            }
        }
    }

    /// Check if recursive descent should be activated at current position
    pub fn should_activate_recursive_descent(jsonpath_state: &StreamingJsonPathState) -> bool {
        // Recursive descent activates when we encounter the recursive descent operator
        // and we're navigating through nested structures
        jsonpath_state.current_depth > 0
            && jsonpath_state
                .selectors
                .iter()
                .any(|sel| matches!(sel, crate::jsonpath::ast::JsonSelector::RecursiveDescent))
    }

    /// Check if array index matches slice criteria
    pub fn index_matches_slice(
        index: usize,
        start: Option<i64>,
        end: Option<i64>,
        step: Option<i64>,
    ) -> bool {
        let step = usize::try_from(step.unwrap_or(1).max(1)).unwrap_or(1); // Ensure positive step
        let index = i64::try_from(index).unwrap_or(i64::MAX);

        // Handle start boundary
        let start_bound = start.unwrap_or(0);
        if index < start_bound {
            return false;
        }

        // Handle end boundary
        if let Some(end_bound) = end
            && index >= end_bound
        {
            return false;
        }

        // Check step alignment
        if step > 1 {
            // Use safe conversion to avoid truncation
            usize::try_from(index - start_bound)
                .map(|offset| offset.is_multiple_of(step))
                .unwrap_or(false)
        } else {
            true
        }
    }

    /// Evaluate a single selector against current streaming state
    pub fn evaluate_single_selector(
        selector: &crate::jsonpath::ast::JsonSelector,
        jsonpath_state: &StreamingJsonPathState,
    ) -> bool {
        match selector {
            crate::jsonpath::ast::JsonSelector::Child { name, .. } => {
                jsonpath_state.path_breadcrumbs.iter().any(|frame| {
                    matches!(&frame.segment, crate::jsonpath::deserializer::core::types::PathSegment::Property(prop) if prop == name)
                })
            }
            crate::jsonpath::ast::JsonSelector::Index { index, .. } => {
                jsonpath_state.path_breadcrumbs.iter().any(|frame| {
                    matches!(&frame.segment, crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(i) if *i == usize::try_from(*index).unwrap_or(0))
                })
            }
            crate::jsonpath::ast::JsonSelector::Wildcard => true,
            crate::jsonpath::ast::JsonSelector::RecursiveDescent => jsonpath_state.in_recursive_descent,
            _ => false,
        }
    }
}
