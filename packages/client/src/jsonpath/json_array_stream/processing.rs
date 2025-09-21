//! Synchronous processing logic for `JsonArrayStream`
//!
//! Contains synchronous processing methods for incremental JSON processing,
//! including chunk processing and `JSONPath` streaming evaluation.

use bytes::Bytes;
use serde::de::DeserializeOwned;

use super::core::JsonArrayStream;
use crate::jsonpath::deserializer::JsonPathDeserializer;
use crate::jsonpath::error::conversions::JsonPathResultExt;

impl<T> JsonArrayStream<T>
where
    T: DeserializeOwned + Send + 'static,
{
    /// Process incoming bytes incrementally and return available results
    ///
    /// This method uses the streaming `JsonPathDeserializer` to process JSON
    /// byte-by-byte without requiring complete JSON documents. Objects are
    /// yielded as soon as they become available during incremental parsing.
    pub fn process_chunk_sync(&mut self, chunk: &Bytes) -> Vec<T> {
        // Append chunk to internal buffer
        if let Err(error) = self
            .buffer
            .extend_from_slice(chunk)
            .map_err(crate::jsonpath::error::JsonPathError::from)
            .with_buffer_context("process_chunk_sync")
        {
            log::error!("Buffer operation failed in sync processing: {}", error);
            return Vec::new();
        }

        // Create a temporary deserializer for this processing session
        let mut deserializer =
            JsonPathDeserializer::<T>::new(&self.path_expression, &mut self.buffer);

        // Collect all available objects from the streaming iterator
        let mut results = Vec::new();
        let iterator = deserializer.process_available();

        for item_result in iterator {
            if let Ok(object) = item_result {
                results.push(object);
            } else {
                // Skip invalid objects, continue processing
            }
        }

        results
    }
}
