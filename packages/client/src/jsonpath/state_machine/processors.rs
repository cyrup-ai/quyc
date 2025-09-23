//! Byte processing implementations for different states
//!
//! This module contains the detailed byte processing logic for each state
//! of the JSON streaming state machine.

use super::types::{JsonStreamState, ProcessResult, StreamStateMachine};
use crate::jsonpath::error::stream_error;

/// Process byte while navigating to `JSONPath` target
pub fn process_navigating_byte(machine: &mut StreamStateMachine, byte: u8) -> ProcessResult {
    match byte {
        b'{' => {
            machine.enter_object();
            ProcessResult::Continue
        }
        b'[' => {
            log::debug!(
                "State machine: Found array start '[' at depth {}",
                machine.stats.current_depth
            );
            machine.enter_array();
            let should_stream = super::utils::is_target_array(machine);
            log::debug!("State machine: is_target_array returned: {should_stream}");
            if should_stream {
                log::debug!("State machine: Transitioning to streaming mode");
                super::transitions::transition_to_streaming(machine);
            } else {
                log::debug!("State machine: Not transitioning to streaming mode");
            }
            ProcessResult::Continue
        }
        b'}' | b']' => {
            if byte == b'}' {
                machine.exit_object();
            } else {
                machine.exit_array();
            }
            ProcessResult::Continue
        }
        _ => ProcessResult::Continue, // Skip whitespace and continue navigating
    }
}

/// Process byte while streaming array elements
pub fn process_streaming_byte(
    machine: &mut StreamStateMachine,
    byte: u8,
    absolute_offset: usize,
) -> ProcessResult {
    match byte {
        b'{' => {
            // Start of new object in array - track start position and transition to ProcessingObject state
            machine.stats.object_start_offset = Some(absolute_offset);
            machine.enter_object();
            super::transitions::transition_to_processing_object(machine);
            ProcessResult::Continue
        }
        b'[' => {
            machine.enter_array();
            ProcessResult::Continue
        }
        b']' => {
            machine.exit_array();
            if machine.stats.current_depth == 0 {
                super::transitions::transition_to_complete(machine);
            }
            ProcessResult::Continue
        }
        b',' => {
            // Array element separator
            ProcessResult::Continue
        }
        _ => ProcessResult::Continue, // Skip whitespace and continue for other bytes
    }
}

/// Process byte while processing JSON object
pub fn process_object_byte(
    machine: &mut StreamStateMachine,
    byte: u8,
    absolute_offset: usize,
) -> ProcessResult {
    match byte {
        b'{' => process_opening_brace(machine),
        b'}' => process_closing_brace(machine, absolute_offset),
        b'"' => process_string_quote(machine),
        b':' => process_key_value_separator(machine),
        b',' => process_property_separator(machine),
        b' ' | b'\t' | b'\n' | b'\r' => ProcessResult::Continue, // Skip whitespace
        b'\\' => process_escape_character(machine),
        _ => process_regular_character(machine, byte),
    }
}

fn process_opening_brace(machine: &mut StreamStateMachine) -> ProcessResult {
    // Only process structural braces when not inside strings
    let mut should_process_brace = false;
    if let JsonStreamState::ProcessingObject {
        in_string,
        escaped,
        brace_depth,
        ..
    } = &mut machine.state
    {
        should_process_brace = !*in_string || *escaped;
        if should_process_brace {
            *brace_depth += 1;
        }
        *escaped = false; // Reset escape state
    }
    if should_process_brace {
        machine.enter_object();
    }
    ProcessResult::Continue
}

fn process_closing_brace(
    machine: &mut StreamStateMachine,
    absolute_offset: usize,
) -> ProcessResult {
    // Only process structural braces when not inside strings
    let mut should_process_brace = false;
    let mut target_depth = 0;
    if let JsonStreamState::ProcessingObject {
        in_string,
        escaped,
        brace_depth,
        depth,
        ..
    } = &mut machine.state
    {
        should_process_brace = !*in_string || *escaped;
        target_depth = *depth;
        if should_process_brace && *brace_depth > 0 {
            *brace_depth -= 1;
        }
        *escaped = false; // Reset escape state
    }

    if should_process_brace {
        machine.exit_object();
        // Object is complete when we exit back to the target depth
        if machine.stats.current_depth == target_depth {
            // Return to streaming state and emit ObjectBoundary
            super::transitions::transition_to_streaming(machine);
            // Use tracked start position for accurate boundaries
            let start_offset = machine.stats.object_start_offset.unwrap_or(absolute_offset);
            machine.stats.object_start_offset = None; // Reset for next object
            return ProcessResult::ObjectBoundary {
                start: start_offset,
                end: absolute_offset + 1,
            };
        }
    }
    ProcessResult::Continue
}

fn process_string_quote(machine: &mut StreamStateMachine) -> ProcessResult {
    // Handle string boundary detection for accurate object parsing
    if let JsonStreamState::ProcessingObject {
        in_string, escaped, ..
    } = &mut machine.state
    {
        if !*escaped {
            // Toggle string state on unescaped quote
            *in_string = !*in_string;
        }
        // Reset escape state after processing quote
        *escaped = false;
    }
    ProcessResult::Continue
}

fn process_key_value_separator(machine: &mut StreamStateMachine) -> ProcessResult {
    // Object key-value separator - reset escape state
    if let JsonStreamState::ProcessingObject { escaped, .. } = &mut machine.state {
        *escaped = false;
    }
    ProcessResult::Continue
}

fn process_property_separator(machine: &mut StreamStateMachine) -> ProcessResult {
    // Object property separator - reset escape state
    if let JsonStreamState::ProcessingObject { escaped, .. } = &mut machine.state {
        *escaped = false;
    }
    ProcessResult::Continue
}

fn process_escape_character(machine: &mut StreamStateMachine) -> ProcessResult {
    // Handle escape sequences in strings
    if let JsonStreamState::ProcessingObject {
        in_string, escaped, ..
    } = &mut machine.state
    {
        if *in_string {
            // Set escape state only when inside a string
            *escaped = true;
        } else {
            // Backslash outside string - invalid JSON
            return ProcessResult::Error(stream_error(
                "unexpected escape character outside string",
                "object_processing",
                false,
            ));
        }
    }
    ProcessResult::Continue
}

fn process_regular_character(machine: &mut StreamStateMachine, byte: u8) -> ProcessResult {
    // Validate escape sequences and reset escape state
    if let JsonStreamState::ProcessingObject {
        escaped, in_string, ..
    } = &mut machine.state
    {
        if *escaped && *in_string {
            // Validate escape sequence character
            match byte {
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
                    // Valid JSON escape sequences
                    *escaped = false;
                    ProcessResult::Continue
                }
                b'u' => {
                    // Unicode escape sequence - for now, accept and reset (full \uXXXX validation would require state tracking)
                    // Production implementation would track the following 4 hex digits
                    *escaped = false;
                    ProcessResult::Continue
                }
                _ => {
                    // Invalid escape sequence
                    *escaped = false;
                    ProcessResult::Error(stream_error(
                        format!("invalid escape sequence '\\{}'", byte as char),
                        "object_processing",
                        false,
                    ))
                }
            }
        } else {
            // Normal character processing - reset escape state
            *escaped = false;
            ProcessResult::Continue
        }
    } else {
        ProcessResult::Continue
    }
}

/// Process byte in finishing state
pub fn process_finishing_byte(_machine: &mut StreamStateMachine, byte: u8) -> ProcessResult {
    match byte {
        b' ' | b'\t' | b'\n' | b'\r' => ProcessResult::Continue, // Skip whitespace
        b'}' | b']' => {
            // Handle closing brackets/braces
            ProcessResult::Continue
        }
        _ => {
            let err = stream_error(
                format!("unexpected byte 0x{byte:02x} in finishing state"),
                "finishing",
                false,
            );
            ProcessResult::Error(err)
        }
    }
}
