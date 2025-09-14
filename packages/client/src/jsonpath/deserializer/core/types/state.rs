use crate::jsonpath::{parser::JsonPathExpression, ast::JsonSelector};

/// Current state of the JSON deserializer
#[derive(Debug, Clone, PartialEq)]
pub enum DeserializerState {
    /// Initial state - waiting for JSON to begin
    Initial,
    /// Navigating through JSON structure to find target location
    Navigating,
    /// Processing array elements at target location
    ProcessingArray,
    /// Processing individual JSON object
    ProcessingObject,
    /// Processing complete
    Complete,
}

/// Complete streaming `JSONPath` evaluation state
#[derive(Debug, Clone)]
pub struct StreamingJsonPathState {
    // === EXISTING INTEGRATION ===
    /// `JSONPath` expression selectors (from `CoreJsonPathEvaluator`)
    pub selectors: Vec<JsonSelector>,
    
    /// Current position in the compiled `JSONPath` selector chain
    /// IMPLEMENTED: Tracks which selector in the expression we're evaluating  
    pub current_selector_index: usize,
    
    /// Maximum number of selectors in the compiled expression
    pub max_selector_count: usize,
    
    // === RECURSIVE DESCENT INTEGRATION ===  
    /// Whether we're currently processing a recursive descent (..) operation
    /// IMPLEMENTED: Controls depth-first search behavior for ".." operator
    pub in_recursive_descent: bool,
    
    /// Stack of recursive descent contexts for nested ".." operations
    /// IMPLEMENTED: Handles complex patterns like "$..[*]..[*]"
    pub recursive_descent_stack: Vec<RecursiveDescentFrame>,
    
    // === NAVIGATION STATE INTEGRATION ===
    /// Navigation history for pattern backtracking and path reconstruction\
    /// IMPLEMENTED: Enables efficient backtracking in complex `JSONPath` expressions
    pub path_breadcrumbs: Vec<PathNavigationFrame>,
    
    // === PERFORMANCE TRACKING ===
    /// Current JSON depth level for performance optimization
    pub current_depth: usize,
    
    /// Maximum allowed depth to prevent stack overflow  
    pub max_depth: usize,
    
    /// Performance metrics for streaming evaluation
    pub evaluation_stats: StreamingStats,
}

/// Recursive descent context frame
#[derive(Debug, Clone)]
pub struct RecursiveDescentFrame {
    /// Depth level where recursive descent started
    pub start_depth: usize,
    
    /// Current depth level in the recursive search
    pub current_depth: usize,
    
    /// Index of the selector that triggered recursive descent
    pub triggering_selector_index: usize,
    
    /// `JSONPath` of the node where recursive descent began
    pub origin_path: String,
    
    /// Whether this frame should continue searching deeper
    pub should_continue: bool,
    
    /// Stack of nodes visited during this recursive descent
    pub visited_nodes: Vec<String>,
}

/// Path navigation breadcrumb for backtracking
#[derive(Debug, Clone)]
pub struct PathNavigationFrame {
    /// Property key or array index
    pub segment: PathSegment,
    
    /// Depth level of this navigation frame
    pub depth: usize,
    
    /// JSON path from root to this point
    pub accumulated_path: String,
    
    /// Whether this frame represents a match
    pub is_match: bool,
    
    /// Selector index that created this frame
    pub selector_index: usize,
}

/// Path segment types for navigation
#[derive(Debug, Clone)]
pub enum PathSegment {
    Property(String),
    ArrayIndex(usize),
    Wildcard,
    RecursiveDescent,
    FilterMatch(String),
}

/// Zero-allocation performance statistics  
#[derive(Debug, Clone, Default)]
pub struct StreamingStats {
    pub nodes_processed: u64,
    pub matches_found: u64,
    pub recursive_descents_performed: u64,
    pub backtrack_operations: u64,
    pub max_depth_reached: usize,
}

/// Comprehensive processing statistics for monitoring and debugging
#[derive(Debug, Clone)]
pub struct ProcessingStats {
    pub buffer_size: usize,
    pub buffer_capacity: usize,
    pub buffer_utilization: f64,
    pub current_depth: usize,
    pub streaming_depth: usize,
    pub selector_progress: f64,
    pub in_recursive_descent: bool,
    pub navigation_frames: usize,
    pub matches_found: u64,
    pub nodes_processed: u64,
    pub processing_efficiency: f64,
    pub should_buffer_current: bool,
}

/// Result of selector advancement
#[derive(Debug)]
pub enum SelectorAdvanceResult {
    Advanced(usize),
    ExpressionComplete,
}

impl StreamingJsonPathState {
    /// Create new state from compiled `JSONPath` expression
    #[must_use] 
    pub fn new(compiled_expression: &JsonPathExpression) -> Self {
        Self {
            selectors: compiled_expression.selectors().to_vec(),
            current_selector_index: 0,
            max_selector_count: compiled_expression.selectors().len(),
            in_recursive_descent: false,
            recursive_descent_stack: Vec::with_capacity(16), // Pre-allocate
            path_breadcrumbs: Vec::with_capacity(32),
            current_depth: 0,
            max_depth: 1000, // Prevent stack overflow
            evaluation_stats: StreamingStats::default(),
        }
    }

    /// Reset state for processing new buffer data while preserving compiled expression
    pub fn reset_for_new_buffer(&mut self) {
        self.current_selector_index = 0;
        self.in_recursive_descent = false;
        self.recursive_descent_stack.clear();
        self.path_breadcrumbs.clear();
        self.current_depth = 0;
        // Keep evaluation_stats for cumulative performance tracking
    }

    /// Check if state indicates completion of `JSONPath` expression evaluation
    #[must_use] 
    pub fn is_expression_complete(&self) -> bool {
        self.current_selector_index >= self.max_selector_count
    }

    /// Update depth tracking
    pub fn enter_depth(&mut self) {
        self.current_depth += 1;
        self.evaluation_stats.max_depth_reached = 
            self.evaluation_stats.max_depth_reached.max(self.current_depth);
    }
    
    pub fn exit_depth(&mut self) {
        if self.current_depth > 0 {
            self.current_depth -= 1;
        }
    }
}

/// Result of processing a JSON chunk
#[derive(Debug)]
pub(crate) struct ProcessingResult {
    /// Object boundaries found during processing (start, end)
    pub object_boundaries: Vec<(usize, usize)>,
    /// Number of bytes processed
    pub bytes_processed: usize,
}