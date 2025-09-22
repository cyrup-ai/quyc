//! Synchronous processing logic for `JsonArrayStream`
//!
//! Contains synchronous processing methods for incremental JSON processing,
//! including chunk processing and `JSONPath` streaming evaluation.

use bytes::Bytes;
use serde::de::DeserializeOwned;

use super::core::JsonArrayStream;
use crate::jsonpath::CoreJsonPathEvaluator;
use crate::jsonpath::error::conversions::JsonPathResultExt;

impl<T> JsonArrayStream<T>
where
    T: DeserializeOwned + Send + 'static,
{
    /// Process incoming bytes incrementally and return available results
    ///
    /// This method uses the same logic as the main `process_response()` path:
    /// 1. Uses state machine to find complete JSON objects in streaming data
    /// 2. Uses `CoreJsonPathEvaluator` to evaluate `JSONPath` expressions
    /// 3. Deserializes matches to target type
    pub fn process_chunk_sync(&mut self, chunk: &Bytes) -> Vec<T> {
        // Append chunk to internal buffer
        if let Err(error) = self
            .buffer
            .extend_from_slice(chunk)
            .map_err(crate::jsonpath::error::JsonPathError::from)
            .with_buffer_context("process_chunk_sync")
        {
            log::error!("Buffer operation failed in sync processing: {error}");
            return Vec::new();
        }

        // Create CoreJsonPathEvaluator using the same logic as process_response()
        let evaluator = match CoreJsonPathEvaluator::new(&self.path_expression.as_string()) {
            Ok(eval) => eval,
            Err(e) => {
                log::error!("Failed to create JSONPath evaluator: {e}");
                return Vec::new();
            }
        };

        // Get buffer content as bytes
        let buffer_bytes = self.buffer.as_bytes().to_vec();
        
        // Process through state machine to find object boundaries (like process_response)
        let boundaries = self.process_bytes(&buffer_bytes, 0);
        
        let mut results = Vec::new();
        
        // Process all boundaries found (same logic as process_chunk_boundaries)
        for boundary in &boundaries {
            // Extract object bytes from buffer
            let object_bytes = &buffer_bytes[boundary.start..boundary.end];
            
            // Try to parse as complete JSON value
            if let Ok(json_value) = serde_json::from_slice::<serde_json::Value>(object_bytes) {
                // Use CoreJsonPathEvaluator to get matches (same as process_response)
                if let Ok(matches) = evaluator.evaluate(&json_value) {
                    for matched_value in matches {
                        if let Ok(typed_obj) = serde_json::from_value::<T>(matched_value) {
                            results.push(typed_obj);
                        }
                    }
                }
            }
        }

        // For simple cases where we have complete JSON in the buffer
        if boundaries.is_empty() && !buffer_bytes.is_empty()
            && let Ok(json_value) = serde_json::from_slice::<serde_json::Value>(&buffer_bytes)
            && let Ok(matches) = evaluator.evaluate(&json_value) {
                for matched_value in matches {
                    if let Ok(typed_obj) = serde_json::from_value::<T>(matched_value) {
                        results.push(typed_obj);
                    }
                }
            }
        results
    }
}
