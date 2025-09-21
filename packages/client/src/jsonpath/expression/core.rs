//! Core `JsonPathExpression` structure and basic methods
//!
//! Provides the main `JSONPath` expression struct with basic accessors
//! and utility methods for compiled `JSONPath` expressions.

use crate::jsonpath::ast::JsonSelector;

/// Compiled `JSONPath` expression optimized for streaming evaluation
#[derive(Debug, Clone)]
pub struct JsonPathExpression {
    /// Optimized selector chain for runtime execution
    selectors: Vec<JsonSelector>,
    /// Original expression string for debugging
    original: String,
    /// Whether this expression targets an array for streaming
    is_array_stream: bool,
}

impl JsonPathExpression {
    /// Create new `JsonPathExpression`
    #[inline]
    #[must_use] 
    pub fn new(selectors: Vec<JsonSelector>, original: String, is_array_stream: bool) -> Self {
        Self {
            selectors,
            original,
            is_array_stream,
        }
    }

    /// Create root `JSONPath` expression ($)
    ///
    /// Returns a compiled expression representing the root selector.
    /// Primarily used for testing and as a base for more complex expressions.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use quyc_client::jsonpath::expression::core::JsonPathExpression;
    /// 
    /// let root_expr = JsonPathExpression::root();
    /// assert_eq!(root_expr.original(), "$");
    /// assert!(!root_expr.is_array_stream());
    /// ```
    #[inline]
    #[must_use]
    pub fn root() -> Self {
        Self::new(
            vec![JsonSelector::Root],
            "$".to_string(),
            false,
        )
    }

    /// Get original `JSONPath` expression string
    #[inline]
    #[must_use] 
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Get original `JSONPath` expression string (alias for original)
    #[inline]
    #[must_use] 
    pub fn as_string(&self) -> String {
        self.original.clone()
    }

    /// Check if this expression targets array elements for streaming
    #[inline]
    #[must_use] 
    pub fn is_array_stream(&self) -> bool {
        self.is_array_stream
    }

    /// Get compiled selector chain
    #[inline]
    #[must_use] 
    pub fn selectors(&self) -> &[JsonSelector] {
        &self.selectors
    }

    /// Check if expression has recursive descent
    #[inline]
    #[must_use] 
    pub fn has_recursive_descent(&self) -> bool {
        self.selectors
            .iter()
            .any(|s| matches!(s, JsonSelector::RecursiveDescent))
    }

    /// Get the starting position of recursive descent in selector chain
    #[inline]
    #[must_use] 
    pub fn recursive_descent_start(&self) -> Option<usize> {
        self.selectors
            .iter()
            .position(|s| matches!(s, JsonSelector::RecursiveDescent))
    }

    /// Get root selector (first non-root selector in expression)
    ///
    /// Returns the first meaningful selector after the root ($) identifier.
    /// This is commonly used to determine the root navigation behavior.
    #[inline]
    #[must_use] 
    pub fn root_selector(&self) -> Option<&JsonSelector> {
        self.selectors
            .iter()
            .find(|selector| !matches!(selector, JsonSelector::Root))
    }


}


