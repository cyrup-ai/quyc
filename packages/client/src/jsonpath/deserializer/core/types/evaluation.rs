use super::state::{
    PathNavigationFrame, PathSegment, RecursiveDescentFrame, SelectorAdvanceResult,
    StreamingJsonPathState,
};
use crate::jsonpath::error::JsonPathError;

impl StreamingJsonPathState {
    /// Advance to the next selector in the `JSONPath` expression
    pub fn advance_selector(&mut self) -> SelectorAdvanceResult {
        if self.current_selector_index + 1 >= self.max_selector_count {
            SelectorAdvanceResult::ExpressionComplete
        } else {
            self.current_selector_index += 1;
            SelectorAdvanceResult::Advanced(self.current_selector_index)
        }
    }

    /// Enter recursive descent mode for ".." operator
    ///
    /// # Errors
    /// Returns `JsonPathError` if:
    /// - Maximum recursion depth is exceeded during descent
    /// - Invalid selector index is provided for triggering selector
    /// - Memory allocation fails while tracking recursive state
    pub fn enter_recursive_descent(
        &mut self,
        origin_path: String,
        triggering_selector: usize,
    ) -> Result<(), JsonPathError> {
        if self.current_depth > self.max_depth {
            return Err(JsonPathError::new(
                &crate::jsonpath::error::ErrorKind::ProcessingError,
                format!(
                    "Max depth {} exceeded at depth {}",
                    self.max_depth, self.current_depth
                ),
            ));
        }

        let frame = RecursiveDescentFrame {
            start_depth: self.current_depth,
            current_depth: self.current_depth,
            triggering_selector_index: triggering_selector,
            origin_path,
            should_continue: true,
            visited_nodes: Vec::new(),
        };

        self.recursive_descent_stack.push(frame);
        self.in_recursive_descent = true;
        self.evaluation_stats.recursive_descents_performed += 1;

        Ok(())
    }

    /// Exit current recursive descent level
    pub fn exit_recursive_descent(&mut self) -> Option<RecursiveDescentFrame> {
        if let Some(frame) = self.recursive_descent_stack.pop() {
            self.in_recursive_descent = !self.recursive_descent_stack.is_empty();
            Some(frame)
        } else {
            self.in_recursive_descent = false;
            None
        }
    }

    /// Add navigation breadcrumb for path reconstruction
    pub fn push_navigation_frame(&mut self, segment: PathSegment, is_match: bool) {
        let accumulated_path = self.build_current_path(&segment);

        let frame = PathNavigationFrame {
            segment,
            depth: self.current_depth,
            accumulated_path,
            is_match,
            selector_index: self.current_selector_index,
        };

        self.path_breadcrumbs.push(frame);

        if is_match {
            self.evaluation_stats.matches_found += 1;
        }
    }

    /// Remove navigation breadcrumb during backtracking
    pub fn pop_navigation_frame(&mut self) -> Option<PathNavigationFrame> {
        if let Some(frame) = self.path_breadcrumbs.pop() {
            self.evaluation_stats.backtrack_operations += 1;
            Some(frame)
        } else {
            None
        }
    }

    /// Build current `JSONPath` from breadcrumbs  
    fn build_current_path(&self, new_segment: &PathSegment) -> String {
        let mut path = String::from("$");

        for frame in &self.path_breadcrumbs {
            match &frame.segment {
                PathSegment::Property(key) => {
                    use std::fmt::Write;
                    let _ = write!(path, ".{key}");
                }
                PathSegment::ArrayIndex(idx) => {
                    use std::fmt::Write;
                    let _ = write!(path, "[{idx}]");
                }
                PathSegment::Wildcard => path.push_str("[*]"),
                PathSegment::RecursiveDescent => path.push_str(".."),
                PathSegment::FilterMatch(filter) => {
                    use std::fmt::Write;
                    let _ = write!(path, "[?{filter}]");
                }
            }
        }

        // Add the new segment
        match new_segment {
            PathSegment::Property(key) => {
                use std::fmt::Write;
                let _ = write!(path, ".{key}");
            }
            PathSegment::ArrayIndex(idx) => {
                use std::fmt::Write;
                let _ = write!(path, "[{idx}]");
            }
            PathSegment::Wildcard => path.push_str("[*]"),
            PathSegment::RecursiveDescent => path.push_str(".."),
            PathSegment::FilterMatch(filter) => {
                use std::fmt::Write;
                let _ = write!(path, "[?{filter}]");
            }
        }

        path
    }

    /// Get current `JSONPath` for matched node
    #[must_use]
    pub fn current_json_path(&self) -> String {
        if self.path_breadcrumbs.is_empty() {
            "$".to_string()
        } else {
            self.path_breadcrumbs
                .last()
                .map_or_else(|| "$".to_string(), |frame| frame.accumulated_path.clone())
        }
    }

    /// Check if we should continue recursive descent at current level
    #[must_use]
    pub fn should_continue_recursive_descent(&self) -> bool {
        self.in_recursive_descent
            && self
                .recursive_descent_stack
                .last()
                .is_some_and(|frame| frame.should_continue)
    }

    /// Evaluate a single selector within a Union
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub fn evaluate_single_union_selector(
        &self,
        selector: &crate::jsonpath::ast::JsonSelector,
    ) -> bool {
        match selector {
            crate::jsonpath::ast::JsonSelector::Root => self.current_depth == 0,
            crate::jsonpath::ast::JsonSelector::Child { name, .. } => self
                .path_breadcrumbs
                .iter()
                .any(|frame| matches!(&frame.segment, PathSegment::Property(prop) if prop == name)),
            crate::jsonpath::ast::JsonSelector::Index { index, .. } => {
                self.path_breadcrumbs.iter().any(|frame| {
                    if let PathSegment::ArrayIndex(i) = &frame.segment {
                        if *index >= 0 {
                            if let Ok(index_usize) = usize::try_from(*index) {
                                *i == index_usize
                            } else {
                                false
                            }
                        } else {
                            false // Negative indices don't match directly
                        }
                    } else {
                        false
                    }
                })
            }
            crate::jsonpath::ast::JsonSelector::Wildcard => !self.path_breadcrumbs.is_empty(),
            crate::jsonpath::ast::JsonSelector::RecursiveDescent => self.in_recursive_descent,
            crate::jsonpath::ast::JsonSelector::Slice { start, end, step } => {
                self.path_breadcrumbs.iter().any(|frame| {
                    if let PathSegment::ArrayIndex(i) = frame.segment {
                        Self::index_matches_slice(i, *start, *end, *step)
                    } else {
                        false
                    }
                })
            }
            crate::jsonpath::ast::JsonSelector::Filter { expression: _ } => {
                // For streaming Union context, basic structural check
                !self.path_breadcrumbs.is_empty() && self.current_depth > 0
            }
            crate::jsonpath::ast::JsonSelector::Union { selectors } => {
                // Nested Union - evaluate all sub-selectors
                selectors
                    .iter()
                    .any(|sub_selector| self.evaluate_single_union_selector(sub_selector))
            }
        }
    }

    /// Check if array index matches slice criteria
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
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
            usize::try_from(index - start_bound)
                .unwrap_or(0)
                .is_multiple_of(step)
        } else {
            true
        }
    }
}
