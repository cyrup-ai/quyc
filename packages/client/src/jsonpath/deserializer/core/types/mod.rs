// Core types and state management
pub mod evaluation;
pub mod iterator;
pub mod parser;
pub mod processing;
pub mod state;

// Re-export core types
pub use state::{
    DeserializerState, PathNavigationFrame, PathSegment, ProcessingStats, RecursiveDescentFrame,
    SelectorAdvanceResult, StreamingJsonPathState, StreamingStats,
};

// Re-export processing types
pub use processing::JsonPathDeserializer;

// Re-export iterator types
pub use iterator::StreamingJsonPathIterator;
