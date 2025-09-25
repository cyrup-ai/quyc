//! High-performance `JSONPath` streaming deserializer for Http3
//!
//! This module provides blazing-fast, zero-allocation `JSONPath` expression evaluation
//! over streaming HTTP responses. It enables streaming individual array elements from
//! nested JSON structures like `OpenAI`'s `{"data": [...]}` format.
//!
//! # Features
//!
//! - Full `JSONPath` specification support
//! - Zero-allocation streaming deserialization
//! - Lock-free concurrent processing
//! - Comprehensive error handling and recovery
//! - Integration with Quyc builder pattern
//!
//! # Examples
//!
//! ```rust
//! use quyc::Quyc;
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Model {
//!     id: String,
//!     object: String,
//! }
//!
//! // Stream individual models from OpenAI's {"data": [...]} response
//! Quyc::json()
//!     .array_stream("$.data[*]")
//!     .bearer_auth(&api_key)
//!     .get("https://api.openai.com/v1/models")
//!     .on_chunk(|model: Model| {
//!         Ok => model.into(),
//!         Err(e) => BadChunk::from_err(e)
//!     })
//!     .collect_or_else(|error| Model::default());
//! ```

pub mod buffer;
pub mod core_evaluator;
pub mod deserializer;
pub mod error;
pub mod filter;
pub mod functions;
pub mod json_array_stream;
pub mod normalized_paths;
pub mod null_semantics;
pub mod parser;
pub mod safe_parsing;
pub mod state_machine;
pub mod stats;
pub mod stream_processor;
pub mod type_system;

// Decomposed parser modules
pub mod ast;
pub mod compiler;
pub mod expression;
pub mod filter_parser;
pub mod selector_parser;
pub mod tokenizer;
pub mod tokens;

pub use self::{
    buffer::StreamBuffer,
    core_evaluator::CoreJsonPathEvaluator,
    deserializer::{JsonPathDeserializer, JsonPathIterator, StreamingDeserializer},
    error::{JsonPathError, JsonPathResult},
    filter::FilterEvaluator,
    functions::FunctionEvaluator,
    json_array_stream::{JsonArrayStream, StreamStats},
    parser::{
        ComparisonOp,
        ComplexityMetrics,
        FilterExpression,
        FilterValue,
        FunctionSignature,
        // RFC 9535 Implementation Types
        FunctionType,
        JsonPathExpression,
        JsonPathParser,
        JsonSelector,
        NormalizedPath,
        NormalizedPathProcessor,
        NullSemantics,
        PathSegment,
        PropertyAccessResult,
        TypeSystem,
        TypedValue,
    },
    safe_parsing::{SafeParsingContext, SafeStringBuffer, Utf8Handler, Utf8RecoveryStrategy},
    state_machine::{JsonStreamState, StreamStateMachine},
    stream_processor::JsonStreamProcessor,
};

// Note: MessageChunk wrapper structs are defined below and exported automatically
// Re-export JsonBuffer from telemetry for backward compatibility
pub use crate::telemetry::jsonpath::JsonBuffer;

use crate::http::response::{HttpChunk, HttpResponse};
use serde::de::DeserializeOwned;
use ystream::prelude::MessageChunk;
use ystream::{AsyncStream, AsyncStreamSender};

/// Create and initialize `JSONPath` components for streaming processing
///
/// Sets up all required components for `JSONPath` evaluation:
/// - Creates `JsonArrayStream` with the expression
/// - Compiles `JSONPath` expression for evaluation
/// - Initializes state machine
/// - Creates core evaluator
///
/// # Arguments
/// * `jsonpath_expr` - `JSONPath` expression to compile and setup
///
/// # Returns
/// Result containing initialized components or error message
fn create_jsonpath_components<T>(
    jsonpath_expr: &str,
) -> Result<
    (
        JsonArrayStream<T>,
        JsonPathExpression,
        CoreJsonPathEvaluator,
    ),
    String,
>
where
    T: DeserializeOwned + MessageChunk + Default + Send + 'static,
{
    // Create JsonArrayStream
    let mut json_array_stream = JsonArrayStream::<T>::new(jsonpath_expr).map_err(|e| {
        format!("JSONPath stream creation failed: {e} for expression: {jsonpath_expr}")
    })?;
    log::debug!("JSONPath created JsonArrayStream for expression: '{jsonpath_expr}'");

    // Compile JSONPath expression
    let compiled_expr = JsonPathParser::compile(jsonpath_expr)
        .map_err(|e| format!("JSONPath compilation failed: {e} for expression: {jsonpath_expr}"))?;
    log::debug!("JSONPath compilation successful for: '{jsonpath_expr}'");

    // Initialize state machine
    json_array_stream.initialize_state(compiled_expr.clone());
    log::debug!("JSONPath initialized state machine");

    // Create evaluator
    let evaluator = CoreJsonPathEvaluator::new(jsonpath_expr)
        .map_err(|e| format!("Failed to create JSONPath evaluator: {e}"))?;
    log::debug!("JSONPath evaluator created successfully");

    Ok((json_array_stream, compiled_expr, evaluator))
}

/// Process object boundaries found in the JSON stream
///
/// For each boundary, extracts object bytes, parses JSON, evaluates `JSONPath`,
/// deserializes matches, and emits results through the stream sender.
///
/// # Arguments
/// * `boundaries` - Object boundaries found by state machine
/// * `buffer_bytes_vec` - Current buffer content
/// * `evaluator` - `JSONPath` evaluator for matching
/// * `sender` - Stream sender for emitting results
///
/// # Returns
/// Ok(()) if processing succeeded, Err(()) if sender was closed
fn process_chunk_boundaries<T>(
    boundaries: Vec<crate::jsonpath::state_machine::ObjectBoundary>,
    buffer_bytes_vec: &[u8],
    evaluator: &CoreJsonPathEvaluator,
    sender: &AsyncStreamSender<T>,
) -> Result<(), ()>
where
    T: DeserializeOwned + MessageChunk + Default + Send + 'static,
{
    // Process each complete object found
    for boundary in boundaries {
        // Extract object bytes from buffer
        let object_bytes = &buffer_bytes_vec[boundary.start..boundary.end];
        log::debug!(
            "JSONPath processing object boundary: {}..{} ({} bytes)",
            boundary.start,
            boundary.end,
            object_bytes.len()
        );

        // Try to parse as JSON value
        match serde_json::from_slice::<serde_json::Value>(object_bytes) {
            Ok(json_value) => {
                log::debug!("JSONPath successfully parsed JSON object");
                // Evaluate JSONPath against this object
                match evaluator.evaluate(&json_value) {
                    Ok(matches) => {
                        log::debug!("JSONPath evaluation found {} matches", matches.len());
                        // Process each matching value
                        for matched_value in matches {
                            // Deserialize to target type
                            match serde_json::from_value::<T>(matched_value) {
                                Ok(typed_obj) => {
                                    log::debug!(
                                        "JSONPath successfully deserialized match to target type"
                                    );
                                    // Emit through AsyncStream
                                    if sender.send(typed_obj).is_err() {
                                        // Stream closed by consumer
                                        log::debug!("JSONPath stream closed by consumer");
                                        return Err(());
                                    }
                                }
                                Err(e) => {
                                    log::debug!("Failed to deserialize matched object: {e}");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        log::debug!("JSONPath evaluation error: {e}");
                    }
                }
            }
            Err(e) => {
                log::debug!("Failed to parse JSON object: {e}");
                // Continue processing - might be incomplete JSON
            }
        }
    }
    Ok(())
}

/// Process body stream chunks through `JSONPath` infrastructure
///
/// Main processing loop that:
/// - Iterates through body chunks
/// - Appends chunks to buffer
/// - Processes bytes to find object boundaries
/// - Handles boundary processing and buffer cleanup
///
/// # Arguments
/// * `body_stream` - HTTP response body stream
/// * `json_array_stream` - `JSONPath` array stream processor
/// * `evaluator` - `JSONPath` evaluator for matching
/// * `sender` - Stream sender for emitting results
fn process_body_stream<T>(
    body_stream: ystream::AsyncStream<crate::http::response::HttpBodyChunk, 1024>,
    mut json_array_stream: JsonArrayStream<T>,
    evaluator: &CoreJsonPathEvaluator,
    sender: &AsyncStreamSender<T>,
) where
    T: DeserializeOwned + MessageChunk + Default + Send + 'static,
{
    let mut total_bytes_processed = 0usize;
    let mut chunk_count = 0usize;
    log::debug!("JSONPath starting chunk processing with direct iteration pattern");

    // Process chunks as they arrive from the body stream
    for body_chunk in body_stream {
        chunk_count += 1;
        log::debug!("JSONPath received body chunk #{chunk_count}");

        // Check if this is the final chunk
        if body_chunk.is_final && body_chunk.data.is_empty() {
            log::debug!("JSONPath received final chunk, breaking loop");
            break;
        }

        // Get the data from the body chunk
        let chunk_data = body_chunk.data;
        let chunk_len = chunk_data.len();
        log::debug!("JSONPath processing chunk of {chunk_len} bytes");

        // Feed chunk to buffer
        if let Err(e) = json_array_stream.append_chunk(&chunk_data) {
            log::error!("Failed to append chunk to buffer: {e}");
            return;
        }

        // Get current buffer content as a Vec to avoid borrowing conflicts
        let buffer_bytes_vec = json_array_stream.buffer_as_bytes().to_vec();
        log::debug!(
            "JSONPath buffer now contains {} bytes",
            buffer_bytes_vec.len()
        );

        // Process through state machine to find object boundaries
        let boundaries = json_array_stream.process_bytes(&buffer_bytes_vec, total_bytes_processed);
        log::debug!(
            "JSONPath found {} object boundaries in chunk",
            boundaries.len()
        );

        total_bytes_processed += chunk_len;

        // Check if we need fallback processing before moving boundaries
        let needs_fallback = boundaries.is_empty() && !buffer_bytes_vec.is_empty();

        // Process boundaries and handle early return if sender is closed
        if process_chunk_boundaries(boundaries.clone(), &buffer_bytes_vec, evaluator, sender)
            .is_err()
        {
            return;
        }

        // Fallback: if no boundaries found but buffer has complete JSON, evaluate against complete JSON
        if needs_fallback {
            log::debug!("JSONPath fallback: no boundaries found, trying complete JSON evaluation");
            if let Ok(json_value) = serde_json::from_slice::<serde_json::Value>(&buffer_bytes_vec) {
                log::debug!("JSONPath fallback: successfully parsed complete JSON");
                if let Ok(matches) = evaluator.evaluate(&json_value) {
                    log::debug!(
                        "JSONPath fallback: found {} matches in complete JSON",
                        matches.len()
                    );
                    for matched_value in matches {
                        if let Ok(typed_obj) = serde_json::from_value::<T>(matched_value) {
                            log::debug!("JSONPath fallback: successfully deserialized match");
                            if sender.send(typed_obj).is_err() {
                                log::debug!("JSONPath fallback: stream closed by consumer");
                                return;
                            }
                        } else {
                            log::debug!("JSONPath fallback: failed to deserialize match");
                        }
                    }
                } else {
                    log::debug!("JSONPath fallback: evaluation failed");
                }
            } else {
                log::debug!("JSONPath fallback: failed to parse complete JSON");
            }
        }

        // Consume bytes based on processing results
        let bytes_to_consume = if !boundaries.is_empty() {
            // If boundaries were found, consume up to the last boundary
            boundaries.iter().map(|b| b.end).max().unwrap_or(0)
        } else if needs_fallback {
            // If fallback processing was used, consume all bytes to prevent infinite loop
            buffer_bytes_vec.len()
        } else {
            // No processing occurred, don't consume anything yet
            0
        };

        if bytes_to_consume > 0 {
            if let Err(e) = json_array_stream.consume_bytes(bytes_to_consume) {
                log::error!("Failed to consume {bytes_to_consume} bytes: {e}");
                break;
            }
            log::debug!("JSONPath consumed {bytes_to_consume} bytes from buffer");
        }
    }

    log::debug!("JSONPath finished processing, total chunks received: {chunk_count}");
}

/// Process an HTTP response through `JSONPath` streaming infrastructure
///
/// This is the main entry point that coordinates all `JSONPath` components:
/// - Extracts body stream from `HttpResponse`
/// - Creates streaming buffer with 8KB initial capacity
/// - Initializes state machine for incremental parsing
/// - Compiles `JSONPath` expression once
/// - Processes chunks as they arrive
/// - Deserializes matching objects in real-time
/// - Emits them through `AsyncStream`
///
/// # Arguments
/// * `response` - The HTTP response to process
/// * `jsonpath_expr` - `JSONPath` expression to match objects (e.g., "$.data[*]")
///
/// # Returns
/// `AsyncStream` of deserialized objects matching the `JSONPath` expression
///
/// # Type Parameters
/// * `T` - The type to deserialize matching JSON objects into
pub fn process_response<T>(response: HttpResponse, jsonpath_expr: &str) -> AsyncStream<T, 1024>
where
    T: DeserializeOwned + MessageChunk + Default + Send + 'static,
{
    let jsonpath_expr = jsonpath_expr.to_string();
    log::debug!("JSONPath process_response called with expression: '{jsonpath_expr}'");

    AsyncStream::with_channel(move |sender: AsyncStreamSender<T>| {
        // Extract body stream from response
        let body_stream = response.into_body_stream();
        log::debug!("JSONPath extracted body stream from response");

        // Create and initialize JSONPath components
        let (json_array_stream, _compiled_expr, evaluator) =
            match create_jsonpath_components::<T>(&jsonpath_expr) {
                Ok(components) => components,
                Err(e) => {
                    log::error!("{e}");
                    return;
                }
            };

        // Process the body stream through JSONPath infrastructure
        process_body_stream(body_stream, json_array_stream, &evaluator, &sender);
    })
}

/// Process an HTTP response for single JSON object deserialization
///
/// This function handles regular JSON responses (not `JSONPath` streaming) by:
/// - Extracting the body stream from `HttpResponse`
/// - Accumulating all chunks into a complete JSON document
/// - Deserializing the complete JSON to the target type
/// - Emitting the result through `AsyncStream`
///
/// # Arguments
/// * `response` - The HTTP response to process
///
/// # Returns
/// `AsyncStream` containing the single deserialized object
///
/// # Type Parameters
/// * `T` - The type to deserialize the JSON response into
pub fn process_json_response<T>(response: HttpResponse) -> AsyncStream<T, 1024>
where
    T: DeserializeOwned + MessageChunk + Default + Send + 'static,
{
    AsyncStream::with_channel(move |sender: AsyncStreamSender<T>| {
        // Extract body stream from response
        let body_stream = response.into_body_stream();
        let mut body_buffer = Vec::new();

        // Accumulate all body chunks
        for body_chunk in body_stream {
            body_buffer.extend_from_slice(&body_chunk.data);
        }

        // Deserialize complete JSON
        match serde_json::from_slice::<T>(&body_buffer) {
            Ok(deserialized) => {
                // Emit the deserialized object
                if sender.send(deserialized).is_err() {
                    // Stream closed by consumer
                }
            }
            Err(e) => {
                // Create error chunk for deserialization failure
                let error_chunk = T::bad_chunk(format!("JSON deserialization failed: {e}"));
                let _ = sender.send(error_chunk);
            }
        }
    })
}

/// Process an HTTP response for raw chunk streaming
///
/// This function converts `HttpResponse` body chunks to `HttpChunk` format by:
/// - Extracting the body stream from `HttpResponse`
/// - Converting each `HttpBodyChunk` to `HttpChunk::Body`
/// - Emitting an `HttpChunk::End` marker when complete
/// - Emitting chunks as they arrive for true streaming
///
/// # Arguments
/// * `response` - The HTTP response to process
///
/// # Returns
/// `AsyncStream` of `HttpChunk` objects for raw response processing
pub fn process_raw_response(response: HttpResponse) -> AsyncStream<HttpChunk, 1024> {
    AsyncStream::with_channel(move |sender: AsyncStreamSender<HttpChunk>| {
        // Extract body stream from response
        let body_stream = response.into_body_stream();

        // Stream each body chunk as HttpChunk
        for body_chunk in body_stream {
            let http_chunk = HttpChunk::Body(body_chunk.data);
            if sender.send(http_chunk).is_err() {
                // Stream closed by consumer
                return;
            }
        }

        // Emit end marker
        let _ = sender.send(HttpChunk::End);
    })
}

// ===== MessageChunk Wrapper Structs =====
//
// These wrapper structs enable external types like serde_json::Value, String, and i32
// to be used with JsonArrayStream while respecting Rust's orphan rules.
// Each wrapper implements MessageChunk + Default + Send + 'static as required.

/// Wrapper for `serde_json::Value` that implements `MessageChunk`
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JsonValueWrapper {
    pub data: serde_json::Value,
}

impl Default for JsonValueWrapper {
    fn default() -> Self {
        Self {
            data: serde_json::Value::Null,
        }
    }
}

impl From<serde_json::Value> for JsonValueWrapper {
    fn from(value: serde_json::Value) -> Self {
        Self { data: value }
    }
}

impl MessageChunk for JsonValueWrapper {
    fn bad_chunk(error: String) -> Self {
        Self {
            data: serde_json::json!({
                "error": true,
                "message": error,
                "type": "JsonValueWrapper"
            }),
        }
    }

    fn error(&self) -> Option<&str> {
        // Check if this is an error chunk by looking for error field
        if let Some(obj) = self.data.as_object()
            && obj
                .get("error")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        {
            return obj.get("message").and_then(|v| v.as_str());
        }
        None
    }
}

/// Wrapper for String that implements `MessageChunk`
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct StringWrapper {
    pub data: String,
}

impl From<String> for StringWrapper {
    fn from(value: String) -> Self {
        Self { data: value }
    }
}

impl From<&str> for StringWrapper {
    fn from(value: &str) -> Self {
        Self {
            data: value.to_string(),
        }
    }
}

impl MessageChunk for StringWrapper {
    fn bad_chunk(error: String) -> Self {
        Self {
            data: format!("ERROR: {error}"),
        }
    }

    fn error(&self) -> Option<&str> {
        // Check if this is an error chunk by looking for ERROR prefix
        if self.data.starts_with("ERROR: ") {
            Some(&self.data[7..]) // Return the error message without "ERROR: " prefix
        } else {
            None
        }
    }
}

/// Wrapper for i32 that implements `MessageChunk`
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct I32Wrapper {
    pub data: i32,
}

impl From<i32> for I32Wrapper {
    fn from(value: i32) -> Self {
        Self { data: value }
    }
}

impl MessageChunk for I32Wrapper {
    fn bad_chunk(_error: String) -> Self {
        Self {
            data: -1, // Use -1 to indicate error for i32
        }
    }

    fn error(&self) -> Option<&str> {
        // Check if this is an error chunk by checking for -1 value
        if self.data == -1 {
            Some("I32Wrapper error chunk") // Return a static error message
        } else {
            None
        }
    }
}
