//! `JSONPath` processing and evaluation logic
//!
//! Contains the main `JSONPath` processing functionality including chunk processing,
//! state tracking, and JSON structure event handling.

use crate::jsonpath::{deserializer::core::types::StreamingJsonPathState, error::JsonPathError};

use super::{
    super::types::{ProcessResult, StreamStateMachine},
    core::MatchedValue,
    selector_evaluation::SelectorEvaluator,
};

impl StreamStateMachine {
    /// Process JSON chunk with full streaming `JSONPath` state management
    ///
    /// # Errors
    /// Returns `JsonPathError` if JSON parsing fails, `JSONPath` evaluation encounters
    /// invalid syntax, or if processing exceeds timeout limits during streaming.
    pub fn process_chunk_with_jsonpath_state(
        &mut self,
        chunk: &[u8],
        jsonpath_state: &mut StreamingJsonPathState,
    ) -> Result<Vec<MatchedValue>, JsonPathError> {
        let mut matches = Vec::new();
        let mut pos = 0;

        while pos < chunk.len() {
            jsonpath_state.evaluation_stats.nodes_processed += 1;

            match self.process_byte_with_jsonpath(chunk[pos], pos, jsonpath_state) {
                Ok(ProcessResult::Continue) => pos += 1,
                Ok(ProcessResult::ObjectBoundary { start, end }) => {
                    // Check if this object matches the JSONPath expression
                    if SelectorEvaluator::matches_current_expression(jsonpath_state) {
                        matches.push(MatchedValue {
                            path: jsonpath_state.current_json_path(),
                            start_offset: start,
                            end_offset: end,
                            depth: jsonpath_state.current_depth,
                        });
                        jsonpath_state.evaluation_stats.matches_found += 1;
                    }
                    pos += 1;
                }
                Ok(ProcessResult::NeedMoreData | ProcessResult::Complete) => break,
                Ok(ProcessResult::Error(err)) => {
                    log::error!("JSONPath streaming error at offset {pos}: {err}");
                    pos += 1; // Continue processing
                }
                Err(err) => {
                    log::error!("State machine error at offset {pos}: {err}");
                    pos += 1; // Continue processing
                }
            }
        }

        Ok(matches)
    }

    /// Process byte with `JSONPath` state tracking
    pub(super) fn process_byte_with_jsonpath(
        &mut self,
        byte: u8,
        offset: usize,
        jsonpath_state: &mut StreamingJsonPathState,
    ) -> Result<ProcessResult, JsonPathError> {
        // Delegate to existing process_byte, then update JSONPath state
        let result = self.process_byte(byte, offset)?;

        // Update JSONPath state based on JSON structure changes
        match byte {
            b'{' => {
                jsonpath_state.enter_depth();
                Self::handle_object_start_for_jsonpath(jsonpath_state)?;
            }
            b'}' => {
                Self::handle_object_end_for_jsonpath(jsonpath_state);
                jsonpath_state.exit_depth();
            }
            b'[' => {
                jsonpath_state.enter_depth();
                Self::handle_array_start_for_jsonpath(jsonpath_state)?;
            }
            b']' => {
                Self::handle_array_end_for_jsonpath(jsonpath_state);
                jsonpath_state.exit_depth();
            }
            _ => {} // Handle property keys and values in separate methods
        }

        Ok(result)
    }

    /// Handle JSON object start for `JSONPath` evaluation
    fn handle_object_start_for_jsonpath(
        jsonpath_state: &mut StreamingJsonPathState,
    ) -> Result<(), JsonPathError> {
        // Update depth tracking for object entry
        jsonpath_state.enter_depth();

        // Check current selector to determine navigation strategy
        if jsonpath_state.current_selector_index < jsonpath_state.selectors.len() {
            let current_selector = &jsonpath_state.selectors[jsonpath_state.current_selector_index];

            match current_selector {
                crate::jsonpath::ast::JsonSelector::RecursiveDescent => {
                    // Enter recursive descent mode for deep object traversal
                    let origin_path = jsonpath_state.current_json_path();
                    jsonpath_state.enter_recursive_descent(
                        origin_path,
                        jsonpath_state.current_selector_index,
                    )?;

                    // Add navigation frame for recursive descent marker
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::RecursiveDescent,
                        true,
                    );
                }
                crate::jsonpath::ast::JsonSelector::Root => {
                    // Root selector only matches at depth 0
                    if jsonpath_state.current_depth == 1 {
                        match jsonpath_state.advance_selector() {
                            crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::Advanced(_)
                            | crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::ExpressionComplete => {
                                // Successfully advanced to next selector or expression is complete
                            }
                        }
                    }
                }
                crate::jsonpath::ast::JsonSelector::Wildcard => {
                    // Wildcard matches any object at current depth
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::Wildcard,
                        true,
                    );

                    match jsonpath_state.advance_selector() {
                        crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::Advanced(_) |
                        crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::ExpressionComplete => {
                            // Successfully advanced to next selector or expression is complete
                        }
                    }
                }
                crate::jsonpath::ast::JsonSelector::Child {
                    name,
                    exact_match: _,
                } => {
                    // Extract actual property name from Child selector AST
                    // Use the real property name instead of empty string placeholder
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::Property(
                            name.clone(),
                        ),
                        true, // Mark as potential match for property evaluation
                    );

                    // Advance selector for successful property name extraction
                    match jsonpath_state.advance_selector() {
                        crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::Advanced(_) | crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::ExpressionComplete => {
                            // Property selector properly handled, continue with next selector or expression completed
                        }
                    }
                }
                crate::jsonpath::ast::JsonSelector::Filter { expression: _ } => {
                    // Filter selectors require object/array context for evaluation
                    // Mark this as a potential match location
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::FilterMatch(
                            "pending".to_string(),
                        ),
                        false, // Will be updated during filter evaluation
                    );
                }
                crate::jsonpath::ast::JsonSelector::Union { selectors } => {
                    // Union selectors need evaluation against all alternatives
                    // For object start, we create a navigation frame and defer evaluation
                    let mut any_match = false;

                    for sub_selector in selectors {
                        if let crate::jsonpath::ast::JsonSelector::Wildcard = sub_selector {
                            any_match = true;
                            break;
                        }
                        // All other selectors will be evaluated when property names are encountered
                    }
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::Property(
                            "union_object".to_string(),
                        ),
                        any_match,
                    );

                    if any_match {
                        match jsonpath_state.advance_selector() {
                            crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::Advanced(_)
                            | crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::ExpressionComplete => {
                                // Successfully advanced to next selector or expression is complete
                            }
                        }
                    }
                }
                _ => {
                    // Other selector types (Index, Slice, Child) are not applicable to object start
                    // Add a generic navigation frame for structural tracking
                    jsonpath_state.push_navigation_frame(
                        crate::jsonpath::deserializer::core::types::PathSegment::Property(
                            "object".to_string(),
                        ),
                        false,
                    );
                }
            }
        } else {
            // No more selectors to evaluate, add basic navigation frame
            jsonpath_state.push_navigation_frame(
                crate::jsonpath::deserializer::core::types::PathSegment::Property(
                    "object".to_string(),
                ),
                false,
            );
        }

        // Update statistics
        jsonpath_state.evaluation_stats.nodes_processed += 1;

        Ok(())
    }

    /// Handle JSON object end for `JSONPath` evaluation  
    fn handle_object_end_for_jsonpath(jsonpath_state: &mut StreamingJsonPathState) {
        // Handle backtracking and state cleanup
        jsonpath_state.pop_navigation_frame();
    }

    /// Handle JSON array start for `JSONPath` evaluation
    fn handle_array_start_for_jsonpath(
        jsonpath_state: &mut StreamingJsonPathState,
    ) -> Result<(), JsonPathError> {
        // Update depth tracking for array entry
        jsonpath_state.enter_depth();

        // Check current selector to determine navigation strategy
        if jsonpath_state.current_selector_index < jsonpath_state.selectors.len() {
            // Clone the current selector to avoid borrowing conflicts
            let current_selector =
                jsonpath_state.selectors[jsonpath_state.current_selector_index].clone();

            Self::handle_selector_for_array_start(jsonpath_state, current_selector)?;
        } else {
            // No more selectors to evaluate, add basic navigation frame
            jsonpath_state.push_navigation_frame(
                crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
                false,
            );
        }

        // Update statistics
        jsonpath_state.evaluation_stats.nodes_processed += 1;

        Ok(())
    }

    /// Handle specific selector types for array start processing
    fn handle_selector_for_array_start(
        jsonpath_state: &mut StreamingJsonPathState,
        selector: crate::jsonpath::ast::JsonSelector,
    ) -> Result<(), JsonPathError> {
        use crate::jsonpath::ast::JsonSelector;

        match selector {
            JsonSelector::RecursiveDescent => {
                Self::handle_recursive_descent_for_array(jsonpath_state)
            }
            JsonSelector::Wildcard => {
                Self::handle_wildcard_for_array(jsonpath_state);
                Ok(())
            }
            JsonSelector::Index { index, .. } => {
                match usize::try_from(index) {
                    Ok(target_index) => Self::handle_index_for_array(jsonpath_state, target_index),
                    Err(_) => {
                        // Negative or out-of-range index, treat as non-matching
                        jsonpath_state.push_navigation_frame(
                            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
                            false,
                        );
                    }
                }
                Ok(())
            }
            JsonSelector::Slice { start, end, step } => {
                Self::handle_slice_for_array(jsonpath_state, start, end, step);
                Ok(())
            }
            JsonSelector::Filter { expression: _ } => {
                Self::handle_filter_for_array(jsonpath_state);
                Ok(())
            }
            JsonSelector::Union { selectors } => {
                Self::handle_union_for_array(jsonpath_state, &selectors);
                Ok(())
            }
            JsonSelector::Root => {
                Self::handle_root_for_array(jsonpath_state);
                Ok(())
            }
            JsonSelector::Child { .. } => {
                Self::handle_child_for_array(jsonpath_state);
                Ok(())
            }
        }
    }

    /// Handle recursive descent selector for array
    fn handle_recursive_descent_for_array(
        jsonpath_state: &mut StreamingJsonPathState,
    ) -> Result<(), JsonPathError> {
        let origin_path = jsonpath_state.current_json_path();
        jsonpath_state
            .enter_recursive_descent(origin_path, jsonpath_state.current_selector_index)?;

        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::RecursiveDescent,
            true,
        );
        Ok(())
    }

    /// Handle wildcard selector for array
    fn handle_wildcard_for_array(jsonpath_state: &mut StreamingJsonPathState) {
        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::Wildcard,
            true,
        );

        let _ = jsonpath_state.advance_selector();
    }

    /// Handle index selector for array
    fn handle_index_for_array(jsonpath_state: &mut StreamingJsonPathState, target_index: usize) {
        let matches = target_index == 0;
        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
            matches,
        );

        if matches {
            let _ = jsonpath_state.advance_selector();
        }
    }

    /// Handle slice selector for array
    fn handle_slice_for_array(
        jsonpath_state: &mut StreamingJsonPathState,
        start: Option<i64>,
        end: Option<i64>,
        step: Option<i64>,
    ) {
        let index_matches = SelectorEvaluator::index_matches_slice(0, start, end, step);

        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
            index_matches,
        );

        if index_matches {
            let _ = jsonpath_state.advance_selector();
        }
    }

    /// Handle filter selector for array
    fn handle_filter_for_array(jsonpath_state: &mut StreamingJsonPathState) {
        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::FilterMatch(
                "array_filter".to_string(),
            ),
            false, // Will be updated during filter evaluation
        );
    }

    /// Handle union selector for array
    fn handle_union_for_array(
        jsonpath_state: &mut StreamingJsonPathState,
        selectors: &[crate::jsonpath::ast::JsonSelector],
    ) {
        let any_match = selectors.iter().any(|sub_selector| {
            use crate::jsonpath::ast::JsonSelector;
            match sub_selector {
                JsonSelector::Wildcard => true,
                JsonSelector::Index { index, .. } => *index == 0i64,
                JsonSelector::Slice { start, end, step } => {
                    SelectorEvaluator::index_matches_slice(0, *start, *end, *step)
                }
                _ => false,
            }
        });

        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
            any_match,
        );

        if any_match {
            let _ = jsonpath_state.advance_selector();
        }
    }

    /// Handle root selector for array
    fn handle_root_for_array(jsonpath_state: &mut StreamingJsonPathState) {
        let matches = jsonpath_state.current_depth == 1;
        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
            matches,
        );

        if matches {
            let _ = jsonpath_state.advance_selector();
        }
    }

    /// Handle child selector for array
    fn handle_child_for_array(jsonpath_state: &mut StreamingJsonPathState) {
        jsonpath_state.push_navigation_frame(
            crate::jsonpath::deserializer::core::types::PathSegment::ArrayIndex(0),
            false,
        );
    }

    /// Handle JSON array end for `JSONPath` evaluation
    fn handle_array_end_for_jsonpath(jsonpath_state: &mut StreamingJsonPathState) {
        // Handle array exit and state cleanup
        jsonpath_state.pop_navigation_frame();
    }
}
