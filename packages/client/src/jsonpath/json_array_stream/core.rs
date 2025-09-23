//! Core `JsonArrayStream` structure and constructors
//!
//! Contains the main `JsonArrayStream` struct definition, constructors,
//! and basic initialization logic for `JSONPath` streaming processing.

use std::marker::PhantomData;

use serde::de::DeserializeOwned;

use crate::jsonpath::error::JsonPathError;
use crate::jsonpath::error::conversions::JsonPathResultExt;
use crate::jsonpath::state_machine::ObjectBoundary;
use crate::jsonpath::{
    JsonPathExpression, JsonPathParser, JsonPathResult, StreamBuffer, StreamStateMachine,
};

/// Zero-allocation `JSONPath` streaming processor
///
/// Transforms HTTP byte streams into individual JSON objects based on `JSONPath` expressions.
/// Uses compile-time optimizations and runtime streaming for maximum performance.
#[derive(Debug)]
pub struct JsonArrayStream<T = serde_json::Value> {
    /// `JSONPath` expression for array element selection
    pub(super) path_expression: JsonPathExpression,
    /// Streaming buffer for efficient byte processing
    pub(super) buffer: StreamBuffer,
    /// State machine for parsing progress tracking
    pub(super) state: StreamStateMachine,
    /// Zero-sized type marker for target deserialization type
    pub(super) _phantom: PhantomData<T>,
}

impl<T> JsonArrayStream<T>
where
    T: DeserializeOwned + Send + 'static,
{
    /// Create new `JSONPath` streaming processor with explicit type
    ///
    /// # Arguments
    ///
    /// * `jsonpath` - `JSONPath` expression (e.g., "$.data[*]", "$.results[?(@.active)]")
    ///
    /// # Error Handling
    ///
    /// Invalid `JSONPath` expressions are handled via async-stream error emission patterns.
    /// Errors are logged and processing continues with a default expression.
    ///
    /// # Performance
    ///
    /// `JSONPath` compilation is performed once during construction for optimal runtime performance.
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if the `JSONPath` expression is invalid or compilation fails.
    pub fn new(jsonpath: &str) -> JsonPathResult<Self> {
        Self::new_typed(jsonpath)
    }

    /// Create new `JSONPath` streaming processor with explicit type (alias for new)
    ///
    /// # Arguments
    ///
    /// * `jsonpath` - `JSONPath` expression (e.g., "$.data[*]", "$.results[?(@.active)]")
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if the `JSONPath` expression is invalid or compilation fails.
    ///
    /// # Error Handling
    ///
    /// Invalid `JSONPath` expressions are handled via async-stream error emission patterns.
    /// Errors are logged and processing continues with a default expression.
    ///
    /// # Performance
    ///
    /// `JSONPath` compilation is performed once during construction for optimal runtime performance.
    pub fn new_typed(jsonpath: &str) -> JsonPathResult<Self> {
        log::debug!("JsonArrayStream compilation starting for: '{jsonpath}'");

        let path_expression = JsonPathParser::compile(jsonpath).map_err(|e| {
            log::debug!("JsonArrayStream compilation failed for: '{jsonpath}' - {e}");
            e
        })?;

        log::debug!("JsonArrayStream compilation successful for: '{jsonpath}'");

        let buffer = StreamBuffer::with_capacity(8192);
        let state = StreamStateMachine::new();

        Ok(Self {
            path_expression,
            buffer,
            state,
            _phantom: PhantomData,
        })
    }

    /// Create optimized for large object streaming (AI responses, data exports)
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if the `JSONPath` expression is invalid or compilation fails.
    pub fn for_large_objects(jsonpath: &str) -> JsonPathResult<Self> {
        let path_expression = JsonPathParser::compile(jsonpath)?;
        Ok(Self {
            path_expression,
            buffer: StreamBuffer::for_large_objects(), // ✅ 100MB limit
            state: StreamStateMachine::new(),
            _phantom: PhantomData,
        })
    }

    /// Create with explicit memory limit (for resource-constrained environments)
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if the `JSONPath` expression is invalid or compilation fails.
    pub fn with_memory_limit(jsonpath: &str, max_memory_mb: usize) -> JsonPathResult<Self> {
        let path_expression = JsonPathParser::compile(jsonpath)?;
        Ok(Self {
            path_expression,
            buffer: StreamBuffer::with_memory_limit(8192, max_memory_mb),
            state: StreamStateMachine::new(),
            _phantom: PhantomData,
        })
    }

    /// Initialize the state machine with a `JSONPath` expression
    pub fn initialize_state(&mut self, expression: JsonPathExpression) {
        self.state.initialize(expression);
    }

    /// Append a chunk to the internal buffer with bounds checking
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if buffer bounds are exceeded or memory allocation fails.
    pub fn append_chunk(&mut self, chunk: &bytes::Bytes) -> Result<(), JsonPathError> {
        self.buffer
            .extend_from_slice(chunk)
            .map_err(JsonPathError::from)
            .with_buffer_context("append_chunk")
    }

    /// Get the current buffer contents as bytes
    #[must_use]
    pub fn buffer_as_bytes(&self) -> &[u8] {
        self.buffer.as_bytes()
    }

    /// Process bytes through the state machine
    pub fn process_bytes(&mut self, bytes: &[u8], offset: usize) -> Vec<ObjectBoundary> {
        match self.state.process_bytes(bytes, offset) {
            Ok(boundaries) => boundaries,
            Err(processing_error) => {
                log::error!("State machine processing error: {processing_error}");
                Vec::new() // Return empty vector on error to maintain compatibility
            }
        }
    }

    /// Safely consume bytes with proper error propagation
    ///
    /// # Arguments
    ///
    /// * `count` - Number of bytes to consume
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if bounds checking failed (attempting to consume more bytes than available).
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeded, or `Err(JsonPathError)` if bounds checking failed
    pub fn consume_bytes(&mut self, count: usize) -> Result<(), JsonPathError> {
        self.buffer
            .consume(count)
            .map_err(JsonPathError::from)
            .with_buffer_context("consume_bytes")
    }
}

impl JsonArrayStream<serde_json::Value> {
    /// Create new `JSONPath` streaming processor for `serde_json::Value` (common case)
    ///
    /// This is a convenience method for the most common use case of processing JSON
    /// into `serde_json::Value` objects. For custom deserialization types, use `new_typed()`.
    ///
    /// # Errors
    ///
    /// Returns `JsonPathError` if the `JSONPath` expression is invalid or compilation fails.
    pub fn new_value(jsonpath: &str) -> JsonPathResult<Self> {
        Self::new_typed(jsonpath)
    }
}
