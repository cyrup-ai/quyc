//! State-specific JSON byte processors
//!
//! Contains specialized byte processing logic for each JSON parsing state,
//! including initial, navigating, array, and object processing states.

use serde::de::DeserializeOwned;

use super::super::iterator::JsonPathIterator;
use super::core::JsonProcessResult;
use crate::jsonpath::error::JsonPathResult;

impl<T> JsonPathIterator<'_, '_, T>
where
    T: DeserializeOwned,
{
    /// Process byte when parser is in initial state
    #[allow(dead_code)]
    #[inline]
    pub(super) fn process_initial_byte(&mut self, byte: u8) -> JsonProcessResult {
        match byte {
            b'{' => {
                self.deserializer.transition_to_processing_object();
                self.deserializer.object_nesting =
                    self.deserializer.object_nesting.saturating_add(1);
                // Process root object regardless of path match
                self.matches_root_object_path(); // Call for side effects if any
                JsonProcessResult::Continue
            }
            b'[' => {
                self.deserializer.transition_to_processing_array();
                self.deserializer.current_depth = self.deserializer.current_depth.saturating_add(1);
                // Push current array index to stack for nested arrays
                self.deserializer
                    .array_index_stack
                    .push(self.deserializer.current_array_index);
                self.deserializer.current_array_index = 0; // Reset for new array
                if self.matches_root_array_path() {
                    self.deserializer.in_target_array = true;
                }
                JsonProcessResult::Continue
            }
            _ => JsonProcessResult::Continue, // Skip whitespace and other characters
        }
    }

    /// Process byte when navigating through JSON structure
    pub(super) fn process_navigating_byte(&mut self, byte: u8) -> JsonProcessResult {
        // Check for recursive descent mode entry before processing
        if !self.deserializer.streaming_state.in_recursive_descent
            && self.should_enter_recursive_descent()
        {
            self.enter_recursive_descent_mode();
        }

        match byte {
            b'{' => {
                self.deserializer.object_nesting =
                    self.deserializer.object_nesting.saturating_add(1);
                self.deserializer.transition_to_processing_object();

                // Update breadcrumbs for recursive descent tracking
                if self.deserializer.streaming_state.in_recursive_descent {
                    self.update_breadcrumbs(None); // Object entry
                }

                if self.matches_current_path() && self.deserializer.in_target_array {
                    self.deserializer.object_buffer.clear();
                    self.deserializer.object_buffer.push(byte);
                    JsonProcessResult::Continue
                } else {
                    JsonProcessResult::Continue
                }
            }
            b'[' => {
                self.deserializer.current_depth = self.deserializer.current_depth.saturating_add(1);
                self.deserializer.transition_to_processing_array();

                // Update breadcrumbs for recursive descent tracking
                if self.deserializer.streaming_state.in_recursive_descent {
                    self.update_breadcrumbs(None); // Array entry
                }

                // Push current array index to stack for nested arrays
                self.deserializer
                    .array_index_stack
                    .push(self.deserializer.current_array_index);
                self.deserializer.current_array_index = 0; // Reset for new array
                if self.matches_current_path() {
                    self.deserializer.in_target_array = true;
                }
                JsonProcessResult::Continue
            }
            b']' => {
                if self.deserializer.in_target_array {
                    self.deserializer.in_target_array = false;
                }
                self.deserializer.current_depth = self.deserializer.current_depth.saturating_sub(1);
                // Restore previous array index from stack
                if let Some(prev_index) = self.deserializer.array_index_stack.pop() {
                    self.deserializer.current_array_index = prev_index;
                }
                if self.deserializer.current_depth == 0 {
                    self.deserializer.transition_to_complete();
                    JsonProcessResult::Complete
                } else {
                    JsonProcessResult::Continue
                }
            }
            b'}' => {
                self.deserializer.object_nesting =
                    self.deserializer.object_nesting.saturating_sub(1);
                if self.deserializer.object_nesting == 0 {
                    self.deserializer.transition_to_complete();
                    JsonProcessResult::Complete
                } else {
                    JsonProcessResult::Continue
                }
            }
            _ => JsonProcessResult::Continue, // Skip whitespace, separators, and other characters
        }
    }

    /// Process byte when inside target array
    pub(super) fn process_array_byte(&mut self, byte: u8) -> JsonProcessResult {
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' => JsonProcessResult::Continue, // Skip whitespace
            b'{' => {
                if self.deserializer.in_target_array && self.matches_current_path() {
                    self.deserializer.object_buffer.clear();
                    self.deserializer.object_buffer.push(byte);
                    self.deserializer.transition_to_processing_object();
                    self.deserializer.object_nesting = 1;
                    JsonProcessResult::Continue
                } else {
                    JsonProcessResult::Continue
                }
            }
            b'[' => {
                self.deserializer.current_depth = self.deserializer.current_depth.saturating_add(1);
                self.deserializer.transition_to_processing_array();
                // Push current array index to stack for nested arrays
                self.deserializer
                    .array_index_stack
                    .push(self.deserializer.current_array_index);
                self.deserializer.current_array_index = 0; // Reset for new array
                JsonProcessResult::Continue
            }
            b']' => {
                // Check if we have a remaining object to process before closing array
                if self.deserializer.in_target_array && !self.deserializer.object_buffer.is_empty()
                {
                    // Last object in array - process it before closing
                    let result = JsonProcessResult::ObjectFound;
                    self.deserializer.in_target_array = false;
                    self.deserializer.current_depth =
                        self.deserializer.current_depth.saturating_sub(1);
                    if let Some(prev_index) = self.deserializer.array_index_stack.pop() {
                        self.deserializer.current_array_index = prev_index;
                    }
                    return result;
                }

                if self.deserializer.in_target_array {
                    self.deserializer.in_target_array = false;
                }
                self.deserializer.current_depth = self.deserializer.current_depth.saturating_sub(1);
                // Restore previous array index from stack
                if let Some(prev_index) = self.deserializer.array_index_stack.pop() {
                    self.deserializer.current_array_index = prev_index;
                }
                if self.deserializer.current_depth == 0 {
                    self.deserializer.transition_to_complete();
                    JsonProcessResult::Complete
                } else {
                    JsonProcessResult::Continue
                }
            }
            b',' => {
                if self.deserializer.in_target_array && !self.deserializer.object_buffer.is_empty()
                {
                    // Complete object found - object_buffer contains a full JSON object
                    JsonProcessResult::ObjectFound
                } else {
                    // Increment array index for next element
                    self.deserializer.current_array_index =
                        self.deserializer.current_array_index.saturating_add(1);
                    JsonProcessResult::Continue
                }
            }
            _ => {
                if self.deserializer.in_target_array {
                    self.deserializer.object_buffer.push(byte);
                }
                JsonProcessResult::Continue
            }
        }
    }

    /// Process byte when inside JSON object
    pub(super) fn process_object_byte(&mut self, byte: u8) -> JsonPathResult<JsonProcessResult> {
        if self.deserializer.in_target_array {
            self.deserializer.object_buffer.push(byte);
        }

        match byte {
            b'"' => {
                // Save current position to potentially backtrack

                // Read the string content to see if it's a target property
                let property_content = self.read_string_value()?;

                // Check if we just read a property name that matches our target
                if self.is_target_property(&property_content) {
                    // Skip whitespace and colon to get to the value
                    self.skip_to_property_value()?;

                    // Read and capture the complete property value as JSON
                    let value_json = self.read_json_value()?;

                    // Store the JSON value in object buffer for deserialization
                    self.deserializer.object_buffer.clear();
                    self.deserializer
                        .object_buffer
                        .extend_from_slice(value_json.as_bytes());
                    self.deserializer.in_target_property = true;

                    return Ok(JsonProcessResult::ObjectFound);
                }

                Ok(JsonProcessResult::Continue)
            }
            b'{' => {
                self.deserializer.object_nesting =
                    self.deserializer.object_nesting.saturating_add(1);
                Ok(JsonProcessResult::Continue)
            }
            b'}' => {
                self.deserializer.object_nesting =
                    self.deserializer.object_nesting.saturating_sub(1);
                if self.deserializer.object_nesting == 0 {
                    // Complete object found - check if we need to exit recursive descent
                    if self.deserializer.streaming_state.in_recursive_descent {
                        // Evaluate if we should continue or exit recursive descent
                        if !self.evaluate_recursive_descent_match() {
                            self.exit_recursive_descent_mode();
                        }
                    }

                    // Check if we have a target property match to return
                    if self.deserializer.in_target_property
                        && !self.deserializer.object_buffer.is_empty()
                    {
                        self.deserializer.in_target_property = false;
                        return Ok(JsonProcessResult::ObjectFound);
                    }

                    Ok(JsonProcessResult::ObjectFound)
                } else {
                    Ok(JsonProcessResult::Continue)
                }
            }
            _ => Ok(JsonProcessResult::Continue),
        }
    }

    /// Check if a property name matches our `JSONPath` target
    fn is_target_property(&self, property_name: &str) -> bool {
        use crate::jsonpath::ast::JsonSelector;

        let selectors = self.deserializer.path_expression.selectors();

        // Look for Child selectors that match this property name
        for selector in selectors {
            if let JsonSelector::Child { name, .. } = selector
                && name == property_name
            {
                return true;
            }
        }

        false
    }

    /// Read string value from current position
    fn read_string_value(&mut self) -> JsonPathResult<String> {
        let mut content = String::new();
        let mut escaped = false;

        while let Some(byte) = self.read_next_byte()? {
            if escaped {
                escaped = false;
                match byte {
                    b'"' => content.push('"'),
                    b'\\' => content.push('\\'),
                    b'/' => content.push('/'),
                    b'b' => content.push('\u{0008}'),
                    b'f' => content.push('\u{000C}'),
                    b'n' => content.push('\n'),
                    b'r' => content.push('\r'),
                    b't' => content.push('\t'),
                    _ => {
                        content.push('\\');
                        content.push(byte as char);
                    }
                }
            } else {
                match byte {
                    b'"' => break, // End of string
                    b'\\' => escaped = true,
                    _ => content.push(byte as char),
                }
            }
        }

        Ok(content)
    }

    /// Skip whitespace and colon to get to property value
    fn skip_to_property_value(&mut self) -> JsonPathResult<()> {
        while let Some(byte) = self.read_next_byte()? {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => {} // Skip whitespace
                _ => break,                        // Found colon or unexpected character, stop
            }
        }
        Ok(())
    }

    /// Read complete JSON value as a JSON string (including quotes for strings)
    fn read_json_value(&mut self) -> JsonPathResult<String> {
        // Skip leading whitespace
        while let Some(byte) = self.read_next_byte()? {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => {}
                b'"' => {
                    // String value - include quotes and read until closing quote
                    let mut value = String::from("\"");
                    let string_content = self.read_string_value()?;
                    value.push_str(&string_content);
                    value.push('"');
                    return Ok(value);
                }
                b'0'..=b'9' | b'-' => {
                    // Number value - read until separator
                    let mut value = String::new();
                    value.push(byte as char);
                    while let Some(next_byte) = self.read_next_byte()? {
                        match next_byte {
                            b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-' => {
                                value.push(next_byte as char);
                            }
                            _ => {
                                // Stop reading number, don't consume this byte
                                break;
                            }
                        }
                    }
                    return Ok(value);
                }
                b't' => {
                    // Boolean true
                    let mut value = String::from("t");
                    for expected in [b'r', b'u', b'e'] {
                        if let Some(next_byte) = self.read_next_byte()? {
                            if next_byte == expected {
                                value.push(next_byte as char);
                            } else {
                                break;
                            }
                        }
                    }
                    return Ok(value);
                }
                b'f' => {
                    // Boolean false
                    let mut value = String::from("f");
                    for expected in [b'a', b'l', b's', b'e'] {
                        if let Some(next_byte) = self.read_next_byte()? {
                            if next_byte == expected {
                                value.push(next_byte as char);
                            } else {
                                break;
                            }
                        }
                    }
                    return Ok(value);
                }
                b'n' => {
                    // Null value
                    let mut value = String::from("n");
                    for expected in [b'u', b'l', b'l'] {
                        if let Some(next_byte) = self.read_next_byte()? {
                            if next_byte == expected {
                                value.push(next_byte as char);
                            } else {
                                break;
                            }
                        }
                    }
                    return Ok(value);
                }
                b'{' => {
                    // Object value - read entire object
                    return self.read_json_object();
                }
                b'[' => {
                    // Array value - read entire array
                    return self.read_json_array();
                }
                _ => {
                    return Ok(String::new()); // Unknown value type
                }
            }
        }
        Ok(String::new())
    }

    /// Read complete JSON object
    fn read_json_object(&mut self) -> JsonPathResult<String> {
        let mut value = String::from("{");
        let mut brace_count = 1;
        let mut in_string = false;
        let mut escaped = false;

        while let Some(byte) = self.read_next_byte()? {
            value.push(byte as char);

            if escaped {
                escaped = false;
                continue;
            }

            match byte {
                b'"' => in_string = !in_string,
                b'\\' if in_string => escaped = true,
                b'{' if !in_string => brace_count += 1,
                b'}' if !in_string => {
                    brace_count -= 1;
                    if brace_count == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }

        Ok(value)
    }

    /// Read complete JSON array
    fn read_json_array(&mut self) -> JsonPathResult<String> {
        let mut value = String::from("[");
        let mut bracket_count = 1;
        let mut in_string = false;
        let mut escaped = false;

        while let Some(byte) = self.read_next_byte()? {
            value.push(byte as char);

            if escaped {
                escaped = false;
                continue;
            }

            match byte {
                b'"' => in_string = !in_string,
                b'\\' if in_string => escaped = true,
                b'[' if !in_string => bracket_count += 1,
                b']' if !in_string => {
                    bracket_count -= 1;
                    if bracket_count == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }

        Ok(value)
    }
}
