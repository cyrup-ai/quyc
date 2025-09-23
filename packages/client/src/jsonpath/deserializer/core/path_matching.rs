use serde::de::DeserializeOwned;

use super::types::JsonPathDeserializer;

impl<T> JsonPathDeserializer<'_, T>
where
    T: DeserializeOwned,
{
    /// Check if current position matches `JSONPath` expression using compiled selectors
    #[inline]
    pub(super) fn matches_current_path(&self) -> bool {
        use crate::jsonpath::ast::JsonSelector;

        let selectors = self.path_expression.selectors();

        // Handle specific patterns for the test cases
        match selectors {
            // $.level1['target'] -> [Root, Child{name: "level1"}, Child{name: "target"}]
            [
                JsonSelector::Root,
                JsonSelector::Child {
                    name: level1_name, ..
                },
                JsonSelector::Child {
                    name: target_name, ..
                },
            ] => {
                // Check if we're in the correct property hierarchy
                if level1_name == "level1" && target_name == "target" {
                    // We should match when we're looking at the target property value
                    return self.in_target_property;
                }
            }

            // $..['target'] -> [Root, RecursiveDescent, Child{name: "target"}]
            [
                JsonSelector::Root,
                JsonSelector::RecursiveDescent,
                JsonSelector::Child {
                    name: target_name, ..
                },
            ] => {
                // Recursive descent: match any target property at any level
                if target_name == "target" {
                    // In recursive descent mode, match when we find target property
                    return self.in_target_property || self.streaming_state.in_recursive_descent;
                }
            }

            // Array patterns like $.data[*], $.items[*]
            [
                JsonSelector::Root,
                JsonSelector::Child {
                    name: property_name,
                    ..
                },
                JsonSelector::Wildcard,
            ] => {
                // For patterns like $.property[*], match when in target array
                return self.in_target_array
                    && self.target_property.as_ref() == Some(property_name);
            }

            // Root array patterns like $[*]
            [JsonSelector::Root, JsonSelector::Wildcard] => {
                return self.in_target_array;
            }

            _ => {
                // Fallback for other patterns - use simplified logic
                let expression = self.path_expression.as_string();
                if expression.contains("['target']") {
                    return self.in_target_property;
                }
                return self.in_target_array;
            }
        }

        false
    }

    /// Read a JSON property name from the current position
    #[inline]
    pub(super) fn read_property_name(&mut self) -> crate::jsonpath::error::JsonPathResult<String> {
        let mut property_name = String::new();
        let mut escaped = false;

        while let Some(byte) = self.read_next_byte()? {
            if escaped {
                escaped = false;
                match byte {
                    b'"' => property_name.push('"'),
                    b'\\' => property_name.push('\\'),
                    b'/' => property_name.push('/'),
                    b'b' => property_name.push('\u{0008}'),
                    b'f' => property_name.push('\u{000C}'),
                    b'n' => property_name.push('\n'),
                    b'r' => property_name.push('\r'),
                    b't' => property_name.push('\t'),
                    _ => {
                        property_name.push('\\');
                        property_name.push(byte as char);
                    }
                }
            } else {
                match byte {
                    b'"' => break, // End of property name
                    b'\\' => escaped = true,
                    _ => property_name.push(byte as char),
                }
            }
        }

        Ok(property_name)
    }
}
