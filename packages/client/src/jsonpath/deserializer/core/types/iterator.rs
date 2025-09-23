use serde::de::DeserializeOwned;

use super::super::super::iterator::JsonPathIterator;
use super::processing::JsonPathDeserializer;
use crate::jsonpath::error::JsonPathError;

/// Streaming `JSONPath` iterator for enhanced streaming processing
pub struct StreamingJsonPathIterator<'de, 'a, T> {
    pub(super) deserializer: &'de mut JsonPathDeserializer<'a, T>,
}

impl<'de, 'a, T> StreamingJsonPathIterator<'de, 'a, T> {
    pub fn new(deserializer: &'de mut JsonPathDeserializer<'a, T>) -> Self {
        Self { deserializer }
    }
}

impl<T> Iterator for StreamingJsonPathIterator<'_, '_, T>
where
    T: DeserializeOwned,
{
    type Item = Result<T, JsonPathError>;

    fn next(&mut self) -> Option<Self::Item> {
        // Process available buffer data through comprehensive streaming JSONPath evaluation
        loop {
            // Check if we have any data to process
            if self.deserializer.buffer.is_empty() {
                return None;
            }

            // Find complete JSON object boundaries in the buffer
            let boundaries = self.deserializer.buffer.find_object_boundaries();
            if boundaries.is_empty() {
                // No complete objects found, need more data
                return None;
            }

            // Process buffer data through comprehensive JSON parsing
            let buffer_start = self.deserializer.buffer_position;
            let buffer_len = self.deserializer.buffer.len();

            // Get the data to process without holding buffer reference
            let process_end = boundaries
                .iter()
                .find(|&&boundary| boundary <= buffer_len)
                .copied()
                .unwrap_or(buffer_len);

            if process_end <= buffer_start {
                // No valid data to process
                return None;
            }

            // Extract chunk to process (copy data to avoid borrowing conflicts)
            let chunk_data = {
                let buffer_data = self.deserializer.buffer.as_bytes();
                if buffer_start < buffer_data.len() && process_end <= buffer_data.len() {
                    buffer_data[buffer_start..process_end].to_vec()
                } else {
                    return None;
                }
            };

            // Process the chunk through comprehensive JSON parsing with owned data
            // Use comprehensive state management from StreamStateMachine
            let mut state_machine = crate::jsonpath::state_machine::StreamStateMachine::new();

            // Process chunk through comprehensive JSONPath state management
            match state_machine.process_chunk_with_jsonpath_state(
                &chunk_data,
                &mut self.deserializer.streaming_state,
            ) {
                Ok(matched_values) => {
                    // Process each matched value found by comprehensive state management
                    for matched_value in matched_values {
                        // Extract JSON data for the matched range
                        let object_data = {
                            let buffer_data = self.deserializer.buffer.as_bytes();
                            let match_start =
                                (buffer_start + matched_value.start_offset).min(buffer_data.len());
                            let match_end =
                                (buffer_start + matched_value.end_offset).min(buffer_data.len());

                            if match_start < buffer_data.len()
                                && match_end <= buffer_data.len()
                                && match_start < match_end
                            {
                                Some(&buffer_data[match_start..match_end])
                            } else {
                                None
                            }
                        };

                        if let Some(json_slice) = object_data {
                            // Attempt deserialization of matched object
                            match serde_json::from_slice::<T>(json_slice) {
                                Ok(deserialized_obj) => {
                                    // Success! Update buffer state and return object
                                    let consumed = matched_value.end_offset;
                                    if self.deserializer.buffer.consume(consumed).is_err() {
                                        return Some(Err(JsonPathError::ProcessingError {
                                            message: "Failed to consume buffer bytes".to_string(),
                                            context: Some("iterator deserialization".to_string()),
                                        }));
                                    }
                                    self.deserializer.buffer_position = 0;

                                    // Update streaming statistics
                                    self.deserializer
                                        .streaming_state
                                        .evaluation_stats
                                        .matches_found += 1;

                                    return Some(Ok(deserialized_obj));
                                }
                                Err(serde_err) => {
                                    // Deserialization failed - log warning and continue
                                    log::warn!(
                                        "Failed to deserialize matched JSON object at path {}: {}",
                                        matched_value.path,
                                        serde_err
                                    );
                                }
                            }
                        }
                    }
                }
                Err(state_error) => {
                    // State management error - log and continue with next chunk
                    log::warn!("JSONPath state management error: {state_error}");
                    self.deserializer.buffer_position = process_end;
                    continue;
                }
            }

            // No matches found in this chunk - continue processing

            // Update buffer position to continue processing
            self.deserializer.buffer_position = process_end;

            // Consume processed data if we've completed processing this chunk
            if process_end >= self.deserializer.buffer_position {
                let consumed = process_end - buffer_start;
                if consumed > 0 {
                    if self.deserializer.buffer.consume(consumed).is_err() {
                        return Some(Err(JsonPathError::ProcessingError {
                            message: "Failed to consume buffer bytes".to_string(),
                            context: Some("iterator buffer management".to_string()),
                        }));
                    }
                    self.deserializer.buffer_position = 0;
                }
            }
        }
    }
}

impl<'a, T> JsonPathDeserializer<'a, T>
where
    T: DeserializeOwned,
{
    /// Process available bytes and yield deserialized objects
    ///
    /// Incrementally parses JSON while evaluating `JSONPath` expressions to identify
    /// and extract individual array elements for deserialization.
    ///
    /// # Returns
    ///
    /// Iterator over successfully deserialized objects of type `T`
    ///
    /// # Performance
    ///
    /// Uses zero-copy byte processing and pre-allocated buffers for optimal performance.
    /// Inlined hot paths minimize function call overhead during streaming.
    pub fn process_available(&mut self) -> JsonPathIterator<'_, 'a, T> {
        // Continue from current buffer position to process newly available data
        // Buffer position tracks our progress through the streaming data
        JsonPathIterator::new(self)
    }

    /// Process available bytes with full `JSONPath` streaming
    pub fn process_available_with_streaming(&mut self) -> StreamingJsonPathIterator<'_, 'a, T> {
        StreamingJsonPathIterator::new(self)
    }
}
