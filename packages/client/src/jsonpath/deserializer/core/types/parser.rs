use serde::de::DeserializeOwned;

use super::iterator::StreamingJsonPathIterator;
use super::state::{PathSegment, ProcessingResult};
use crate::jsonpath::error::JsonPathError;

/// Represents a depth change during JSON parsing
#[derive(Debug, Clone)]
pub(super) enum DepthChange {
    EnterObject,
    ExitObject,
    EnterArray,
    ExitArray,
}

impl<T> StreamingJsonPathIterator<'_, '_, T>
where
    T: DeserializeOwned,
{
    /// Process JSON chunk through streaming state machine with `JSONPath` evaluation
    pub(super) fn process_json_chunk(&mut self, chunk: &[u8]) -> Result<(), JsonPathError> {
        // First perform UTF-8 security validation on the chunk
        let validation_context =
            crate::jsonpath::safe_parsing::SafeParsingContext::with_limits(10_000, true);
        if let Err(validation_error) = validation_context.validate_utf8_strict(chunk) {
            return Err(crate::jsonpath::error::invalid_expression_error(
                "",
                format!("UTF-8 validation failed during chunk processing: {validation_error}"),
                None,
            ));
        }

        self.process_json_structure(chunk)
    }

    /// Process JSON structure without security validation (for internal use after validation)
    pub(super) fn process_json_structure(&mut self, chunk: &[u8]) -> Result<(), JsonPathError> {
        let mut brace_depth = 0;
        let mut in_string = false;
        let mut escape_next = false;
        let mut current_property = String::new();
        let mut in_property_name = false;
        let mut array_index = 0;

        for &byte in chunk {
            // Update streaming state based on JSON structure
            match byte {
                b'\\' if in_string => {
                    escape_next = true;
                    continue;
                }
                b'"' if !escape_next => {
                    if in_string {
                        in_string = false;
                        if in_property_name {
                            in_property_name = false;
                            // We've completed parsing a property name
                            self.handle_property_name(&current_property);
                            current_property.clear();
                        }
                    } else {
                        in_string = true;
                        in_property_name = brace_depth > 0; // We're in an object context
                    }
                }
                b'{' if !in_string => {
                    brace_depth += 1;
                    self.deserializer.streaming_state.enter_depth();
                    self.handle_object_start()?;
                }
                b'}' if !in_string => {
                    brace_depth -= 1;
                    self.handle_object_end();
                    self.deserializer.streaming_state.exit_depth();
                }
                b'[' if !in_string => {
                    self.deserializer.streaming_state.enter_depth();
                    self.handle_array_start();
                    array_index = 0;
                }
                b']' if !in_string => {
                    self.handle_array_end();
                    self.deserializer.streaming_state.exit_depth();
                }
                b',' if !in_string => {
                    if brace_depth == 0 {
                        // Array element separator at top level
                        array_index += 1;
                        self.handle_array_element_separator(array_index);
                    }
                }
                _ => {
                    if in_string && in_property_name {
                        current_property.push(byte as char);
                    }
                }
            }

            escape_next = false;

            // Update node processing stats
            self.deserializer
                .streaming_state
                .evaluation_stats
                .nodes_processed += 1;
        }

        Ok(())
    }

    /// Process JSON chunk with owned data to avoid borrowing conflicts
    pub(super) fn process_json_chunk_owned(
        &mut self,
        chunk_data: &[u8],
    ) -> Result<ProcessingResult, JsonPathError> {
        let mut brace_depth = 0;
        let mut in_string = false;
        let mut escape_next = false;
        let mut current_property = String::new();
        let mut in_property_name = false;
        let mut array_index = 0;
        let mut object_boundaries = Vec::new();
        let mut current_object_start = None;

        for (pos, &byte) in chunk_data.iter().enumerate() {
            match byte {
                b'\\' if in_string => {
                    escape_next = true;
                    continue;
                }
                b'"' if !escape_next => {
                    if in_string {
                        in_string = false;
                        if in_property_name {
                            in_property_name = false;
                            // We've completed parsing a property name
                            self.handle_property_name(&current_property);
                            current_property.clear();
                        }
                    } else {
                        in_string = true;
                        in_property_name = brace_depth > 0; // We're in an object context
                    }
                }
                b'{' if !in_string => {
                    if brace_depth == 0 {
                        current_object_start = Some(pos);
                    }
                    brace_depth += 1;
                    self.deserializer.streaming_state.enter_depth();
                    self.handle_object_start()?;
                }
                b'}' if !in_string => {
                    brace_depth -= 1;
                    self.handle_object_end();
                    self.deserializer.streaming_state.exit_depth();
                    if brace_depth == 0
                        && let Some(start) = current_object_start
                    {
                        object_boundaries.push((start, pos + 1));
                        current_object_start = None;
                    }
                }
                b'[' if !in_string => {
                    self.deserializer.streaming_state.enter_depth();
                    self.handle_array_start();
                    array_index = 0;
                }
                b']' if !in_string => {
                    self.handle_array_end();
                    self.deserializer.streaming_state.exit_depth();
                }
                b',' if !in_string => {
                    if brace_depth == 0 {
                        // Array element separator at top level
                        array_index += 1;
                        self.handle_array_element_separator(array_index);
                    }
                }
                _ => {
                    if in_string && in_property_name {
                        current_property.push(byte as char);
                    }
                }
            }

            escape_next = false;

            // Update node processing stats
            self.deserializer
                .streaming_state
                .evaluation_stats
                .nodes_processed += 1;
        }

        Ok(ProcessingResult {
            object_boundaries,
            bytes_processed: chunk_data.len(),
        })
    }

    /// Handle property name encountered during JSON parsing
    pub(super) fn handle_property_name(&mut self, property_name: &str) {
        let state = &mut self.deserializer.streaming_state;

        // Check if this property matches current selector
        let is_match = if state.current_selector_index < state.selectors.len() {
            match &state.selectors[state.current_selector_index] {
                crate::jsonpath::ast::JsonSelector::Child { name, .. } => property_name == name,
                crate::jsonpath::ast::JsonSelector::Wildcard => true,
                _ => false,
            }
        } else {
            false
        };

        // Add navigation frame for this property
        state.push_navigation_frame(PathSegment::Property(property_name.to_string()), is_match);

        // Advance selector if we have a match
        if is_match {
            match state.advance_selector() {
                crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::Advanced(_)
                | crate::jsonpath::deserializer::core::types::SelectorAdvanceResult::ExpressionComplete => {
                    // Successfully advanced to next selector or reached end of expression
                }
            }
        }
    }

    /// Handle JSON object start during parsing
    pub(super) fn handle_object_start(&mut self) -> Result<(), JsonPathError> {
        let state = &mut self.deserializer.streaming_state;

        // Check if we should enter recursive descent mode
        if !state.in_recursive_descent
            && state.current_selector_index < state.selectors.len()
            && matches!(
                state.selectors[state.current_selector_index],
                crate::jsonpath::ast::JsonSelector::RecursiveDescent
            )
        {
            state.enter_recursive_descent(
                format!("$.object_at_depth_{}", state.current_depth),
                state.current_selector_index,
            )?;
        }

        Ok(())
    }

    /// Handle JSON object end during parsing
    pub(super) fn handle_object_end(&mut self) {
        // Pop navigation frame for object exit
        self.deserializer.streaming_state.pop_navigation_frame();
    }

    /// Handle JSON array start during parsing  
    pub(super) fn handle_array_start(&mut self) {
        let state = &mut self.deserializer.streaming_state;

        // Add navigation frame for array entry
        state.push_navigation_frame(
            PathSegment::ArrayIndex(0),
            false, // Will be updated when we process array elements
        );
    }

    /// Handle JSON array end during parsing
    pub(super) fn handle_array_end(&mut self) {
        self.deserializer.streaming_state.pop_navigation_frame();
    }

    /// Handle array element separator (comma) during parsing
    pub(super) fn handle_array_element_separator(&mut self, array_index: usize) {
        let state = &mut self.deserializer.streaming_state;

        // Check if current selector expects this array index
        let is_match = if state.current_selector_index < state.selectors.len() {
            match &state.selectors[state.current_selector_index] {
                crate::jsonpath::ast::JsonSelector::Index { index, .. } => {
                    i64::try_from(array_index).unwrap_or(i64::MAX) == *index
                }
                crate::jsonpath::ast::JsonSelector::Wildcard => true,
                _ => false,
            }
        } else {
            false
        };

        // Update the current navigation frame or add new one
        if let Some(last_frame) = state.path_breadcrumbs.last_mut()
            && matches!(last_frame.segment, PathSegment::ArrayIndex(_))
        {
            last_frame.segment = PathSegment::ArrayIndex(array_index);
            last_frame.is_match = is_match;
        }
    }
}
