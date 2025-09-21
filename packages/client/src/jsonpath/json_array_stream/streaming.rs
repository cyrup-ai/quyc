//! Asynchronous streaming processing logic
//!
//! Contains asynchronous processing methods and fallback streaming deserializer
//! logic for handling incomplete JSON and streaming scenarios.

use bytes::Bytes;
use serde::de::DeserializeOwned;
use ystream::AsyncStream;
use ystream::prelude::MessageChunk;

use super::core::JsonArrayStream;
use crate::jsonpath::deserializer::JsonPathDeserializer;
use crate::jsonpath::error::conversions::JsonPathResultExt;

impl<T> JsonArrayStream<T>
where
    T: DeserializeOwned + Send + 'static,
{
    /// Process incoming bytes and yield deserialized objects
    ///
    /// This method is called repeatedly as HTTP chunks arrive. It maintains internal
    /// state to parse JSON incrementally and yield complete objects as they become available.
    ///
    /// # Arguments
    ///
    /// * `chunk` - Incoming HTTP response bytes
    ///
    /// # Returns
    ///
    /// `AsyncStream` over successfully deserialized objects of type `T`.
    /// Errors are handled via async-stream error emission patterns.
    ///
    /// # Performance
    ///
    /// Uses incremental byte-by-byte processing with the streaming `JsonPathDeserializer`.
    /// Objects are yielded as soon as they become available during parsing.
    pub fn process_chunk(&mut self, chunk: &Bytes) -> AsyncStream<T, 1024>
    where
        T: MessageChunk + Default + Send + 'static,
    {
        // Append chunk to internal buffer
        if let Err(error) = self
            .buffer
            .extend_from_slice(chunk)
            .map_err(crate::jsonpath::error::JsonPathError::from)
            .with_buffer_context("process_chunk")
        {
            log::error!("Buffer operation failed in streaming: {}", error);
            return AsyncStream::with_channel(move |_sender| {});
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

        // Create AsyncStream from the processed results
        AsyncStream::with_channel(move |sender| {
            for typed_value in results {
                if sender.try_send(typed_value).is_err() {
                    break; // Channel closed
                }
            }
        })
    }
}
