// Core types and state management
pub mod state;
pub mod evaluation;
pub mod processing;
pub mod iterator;
pub mod parser;

// Re-export core types
pub use state::{
    DeserializerState,
    StreamingJsonPathState,
    RecursiveDescentFrame,
    PathNavigationFrame,
    PathSegment,
    StreamingStats,
    ProcessingStats,
    SelectorAdvanceResult,
};

// Re-export processing types
pub use processing::JsonPathDeserializer;

// Re-export iterator types
pub use iterator::StreamingJsonPathIterator;