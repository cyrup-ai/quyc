//! State machine core processing engine
//!
//! This module contains the main processing logic for the JSON streaming
//! state machine, including byte processing and state management.
//!
//! The module has been decomposed into logical components:
//! - `core`: Basic state machine operations and byte processing
//! - `jsonpath_processing`: `JSONPath` evaluation and chunk processing
//! - `selector_evaluation`: Selector matching and evaluation logic
//! - `utils`: Utility functions and helpers

pub mod core;
pub mod jsonpath_processing;
pub mod selector_evaluation;
pub mod utils;

// Re-export all public types and functions for backward compatibility
// pub use core::{MatchedValue};

// The jsonpath_processing module contains impl blocks for StreamStateMachine
// which will automatically be available when the type is in scope
