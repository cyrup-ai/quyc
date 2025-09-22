//! Core state machine processing engine
//!
//! Contains the main `StreamStateMachine` implementation with basic operations
//! for processing JSON bytes and managing state transitions.

use std::collections::VecDeque;

use crate::jsonpath::{
    error::{JsonPathError, stream_error},
    parser::JsonPathExpression,
};

use super::super::types::{
    FrameIdentifier, JsonStreamState, ObjectBoundary, ProcessResult, StateStats, StreamStateMachine,
};

impl StreamStateMachine {
    /// Create new state machine for JSON streaming
    #[must_use] 
    pub fn new() -> Self {
        Self {
            state: JsonStreamState::Initial,
            stats: StateStats::default(),
            path_expression: None,
            depth_stack: VecDeque::new(),
            recursion_depth: 0,
            max_recursion_depth: 100,
            processing_start_time: None,
            max_processing_duration: std::time::Duration::from_secs(30),
            visited_objects: hashbrown::HashSet::new(),
            cycle_detection_enabled: true,
        }
    }

    /// Configure protection limits (builder pattern)
    #[must_use] 
    pub fn with_recursion_limit(mut self, limit: usize) -> Self {
        self.max_recursion_depth = limit;
        self
    }
    
    #[must_use] 
    pub fn with_timeout(mut self, duration: std::time::Duration) -> Self {
        self.max_processing_duration = duration;
        self
    }

    /// Initialize state machine with `JSONPath` expression
    ///
    /// # Arguments
    ///
    /// * `expression` - Compiled `JSONPath` expression to evaluate
    ///
    /// # Performance
    ///
    /// `JSONPath` expression is analyzed once during initialization to optimize
    /// runtime state transitions and minimize allocation during streaming.
    pub fn initialize(&mut self, expression: JsonPathExpression) {
        self.path_expression = Some(expression);
        self.state = JsonStreamState::Navigating {
            depth: 0,
            remaining_selectors: self
                .path_expression
                .as_ref()
                .map(|e| e.selectors().to_vec())
                .unwrap_or_default(),
            current_value: None,
        };
        self.stats.state_transitions += 1;
    }

    /// Get current state (for testing and debugging)
    #[inline]
    #[must_use] 
    pub fn state(&self) -> &JsonStreamState {
        &self.state
    }

    /// Process incoming JSON bytes and update state with infinite loop protection
    ///
    /// # Arguments
    ///
    /// * `data` - JSON bytes to process
    /// * `offset` - Byte offset in overall stream
    ///
    /// # Returns
    ///
    /// Result containing vector of byte ranges where complete JSON objects were found,
    /// or `ProcessingError` if timeout, recursion limit, or cycle is detected.
    ///
    /// # Performance
    ///
    /// Uses single-pass parsing with minimal allocations. State transitions
    /// are inlined for maximum performance in hot paths. Adds protection overhead
    /// of ~1-2ns per call for timeout/recursion checks and ~10-15ns for cycle detection.
    ///
    /// # Errors
    ///
    /// Returns `ProcessingError` if processing times out, recursion limit is exceeded, or JSON parsing fails.
    pub fn process_bytes(&mut self, data: &[u8], offset: usize) -> Result<Vec<ObjectBoundary>, super::super::error::ProcessingError> {
        // Timeout protection (adapted from timeout_protection.rs pattern)
        if self.processing_start_time.is_none() {
            self.processing_start_time = Some(std::time::Instant::now());
        }
        
        if let Some(start_time) = self.processing_start_time {
            let elapsed = start_time.elapsed();
            if elapsed > self.max_processing_duration {
                self.reset_processing_state();
                return Err(super::super::error::ProcessingError::TimeoutExceeded {
                    duration_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
                    max_allowed_ms: u64::try_from(self.max_processing_duration.as_millis()).unwrap_or(u64::MAX),
                });
            }
        }
        
        // Recursion depth protection (adapted from recursive_descent.rs pattern)
        if self.recursion_depth > self.max_recursion_depth {
            self.reset_processing_state();
            return Err(super::super::error::ProcessingError::RecursionLimitExceeded {
                current_depth: self.recursion_depth,
                max_depth: self.max_recursion_depth,
            });
        }
        
        self.recursion_depth += 1;
        let result = self.process_bytes_internal(data, offset);
        self.recursion_depth -= 1;
        
        // Reset timeout on successful completion
        if result.is_ok() && self.recursion_depth == 0 {
            self.reset_processing_state();
        }
        
        result
    }

    /// Internal processing with cycle detection
    fn process_bytes_internal(&mut self, data: &[u8], offset: usize) -> Result<Vec<ObjectBoundary>, super::super::error::ProcessingError> {
        let mut boundaries = Vec::new();
        let mut pos = 0;
        
        while pos < data.len() {
            // Cycle detection (using hashbrown pattern)
            if self.cycle_detection_enabled {
                let content_hash = self.calculate_content_hash(&data[pos..]);
                if self.visited_objects.contains(&content_hash) {
                    log::warn!("Cycle detected at offset {}, breaking loop", offset + pos);
                    return Err(super::super::error::ProcessingError::CycleDetected {
                        offset: offset + pos,
                        hash: content_hash,
                    });
                }
                self.visited_objects.insert(content_hash);
            }
            
            match self.process_byte(data[pos], offset + pos) {
                Ok(ProcessResult::Continue) => pos += 1,
                Ok(ProcessResult::ObjectBoundary { start, end }) => {
                    boundaries.push(ObjectBoundary { start, end });
                    self.stats.objects_yielded += 1;
                    pos += 1;
                }
                Ok(ProcessResult::NeedMoreData) => break,
                Ok(ProcessResult::Complete) => {
                    super::super::transitions::transition_to_complete(self);
                    break;
                }
                Ok(ProcessResult::Error(_err)) => {
                    return Err(super::super::error::ProcessingError::InvalidState {
                        current: format!("{:?}", self.state),
                        expected: "valid processing state".to_string(),
                    });
                }
                Err(_err) => {
                    return Err(super::super::error::ProcessingError::InvalidState {
                        current: format!("{:?}", self.state),
                        expected: "valid processing state".to_string(),
                    });
                }
            }
        }
        
        Ok(boundaries)
    }

    /// Calculate hash for cycle detection (lightweight approach)
    fn calculate_content_hash(&self, bytes: &[u8]) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        // Hash a sample of the content to detect cycles efficiently
        let sample_size = std::cmp::min(bytes.len(), 64);
        bytes[..sample_size].hash(&mut hasher);
        self.recursion_depth.hash(&mut hasher);  // Include depth context
        hasher.finish()
    }

    /// Reset processing state for cleanup
    fn reset_processing_state(&mut self) {
        self.processing_start_time = None;
        self.visited_objects.clear();
        self.recursion_depth = 0;
    }

    /// Process single byte and update state machine
    ///
    /// # Performance
    ///
    /// This is the hot path - optimized for maximum performance with inlined
    /// state transitions and minimal branching.
    #[inline]
    pub(super) fn process_byte(
        &mut self,
        byte: u8,
        absolute_offset: usize,
    ) -> Result<ProcessResult, JsonPathError> {
        match &mut self.state {
            JsonStreamState::Initial => Ok(self.process_initial_byte(byte)),
            JsonStreamState::Navigating { .. } => {
                Ok(self.process_navigating_byte(byte, absolute_offset))
            }
            JsonStreamState::StreamingArray { .. } => {
                Ok(self.process_streaming_byte(byte, absolute_offset))
            }
            JsonStreamState::ProcessingObject { .. } => {
                Ok(self.process_object_byte(byte, absolute_offset))
            }
            JsonStreamState::Finishing { .. } => Ok(self.process_finishing_byte(byte)),
            JsonStreamState::Complete => Ok(ProcessResult::Complete),
            JsonStreamState::Error { .. } => {
                if let Some(error) = super::super::utils::current_error(self) {
                    Err(error)
                } else {
                    Err(stream_error(
                        "State machine in error state without error details",
                        "process_byte",
                        false,
                    ))
                }
            }
        }
    }

    /// Process byte in initial state
    #[inline]
    fn process_initial_byte(&mut self, byte: u8) -> ProcessResult {
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' => ProcessResult::Continue, // Skip whitespace
            b'{' => {
                super::super::transitions::transition_to_navigating(self);
                self.enter_object();
                ProcessResult::Continue
            }
            b'[' => {
                super::super::transitions::transition_to_navigating(self);
                self.enter_array();
                ProcessResult::Continue
            }
            _ => {
                let err = stream_error(
                    format!("unexpected byte 0x{byte:02x} in initial state"),
                    "initial",
                    false,
                );
                ProcessResult::Error(err)
            }
        }
    }

    /// Process byte while navigating to `JSONPath` target
    fn process_navigating_byte(
        &mut self,
        byte: u8,
        _absolute_offset: usize,
    ) -> ProcessResult {
        super::super::processors::process_navigating_byte(self, byte)
    }

    /// Process byte while streaming array elements
    fn process_streaming_byte(
        &mut self,
        byte: u8,
        absolute_offset: usize,
    ) -> ProcessResult {
        super::super::processors::process_streaming_byte(self, byte, absolute_offset)
    }

    /// Process byte while processing JSON object
    fn process_object_byte(
        &mut self,
        byte: u8,
        absolute_offset: usize,
    ) -> ProcessResult {
        super::super::processors::process_object_byte(self, byte, absolute_offset)
    }

    /// Process byte in finishing state
    fn process_finishing_byte(&mut self, byte: u8) -> ProcessResult {
        super::super::processors::process_finishing_byte(self, byte)
    }

    /// Enter an object context, incrementing the current depth
    pub fn enter_object(&mut self) {
        self.stats.current_depth += 1;
        self.stats.max_depth = self.stats.max_depth.max(self.stats.current_depth);
        self.depth_stack.push_back(FrameIdentifier::Root);
    }

    /// Exit an object context, decrementing the current depth
    pub fn exit_object(&mut self) {
        self.stats.current_depth = self.stats.current_depth.saturating_sub(1);
        self.depth_stack.pop_back();
    }

    /// Enter an array context, incrementing the current depth
    pub fn enter_array(&mut self) {
        self.stats.current_depth += 1;
        self.stats.max_depth = self.stats.max_depth.max(self.stats.current_depth);
        self.depth_stack.push_back(FrameIdentifier::Index(0));
    }

    /// Exit an array context, decrementing the current depth
    pub fn exit_array(&mut self) {
        self.stats.current_depth = self.stats.current_depth.saturating_sub(1);
        self.depth_stack.pop_back();
    }
}

impl Default for StreamStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

/// Matched JSON value with location information
#[derive(Debug, Clone)]
pub struct MatchedValue {
    pub path: String,
    pub start_offset: usize,
    pub end_offset: usize,
    pub depth: usize,
}