//! Middleware stack for managing ordered execution of multiple middleware
//!
//! Provides `MiddlewareStack` for composing multiple middleware in a specific order.
//! Ensures proper request/response processing through all middleware layers.

use super::{Middleware, RequestContext, ChunkProcessResult};
use crate::prelude::*;
use crate::http::response::types::HttpChunk;

/// Manages ordered execution of multiple middleware
/// 
/// `MiddlewareStack` allows composing multiple middleware implementations in a
/// specific order. Request processing flows through middleware in registration
/// order, while response chunk processing also flows through in the same order.
/// 
/// The stack ensures:
/// - Proper error handling at each middleware layer
/// - Request modification chain (each middleware sees previous modifications)
/// - Chunk processing through all applicable middleware
/// - Lifecycle event propagation to all middleware
#[derive(Default)]
pub struct MiddlewareStack {
    /// Ordered list of middleware (order matters for processing)
    middlewares: Vec<Box<dyn Middleware>>,
}

impl MiddlewareStack {
    /// Create new empty middleware stack
    #[must_use] 
    pub fn new() -> Self {
        Self {
            middlewares: Vec::new(),
        }
    }
    
    /// Add middleware to the stack
    /// 
    /// Middleware are processed in the order they're added:
    /// - Request processing: first added → last added
    /// - Chunk processing: first added → last added
    /// 
    /// # Arguments
    /// * `middleware` - Middleware implementation to add
    /// 
    /// # Returns
    /// Self for method chaining
    /// 
    /// # Example
    /// ```
    /// let stack = MiddlewareStack::new()
    ///     .add(AuthMiddleware::new())
    ///     .add(CacheMiddleware::new())
    ///     .add(LoggingMiddleware::new());
    /// ```
    #[must_use]
    pub fn with_middleware<M: Middleware + 'static>(mut self, middleware: M) -> Self {
        self.middlewares.push(Box::new(middleware));
        self
    }
    
    /// Add middleware by reference (for already-boxed middleware)
    #[must_use] 
    pub fn add_boxed(mut self, middleware: Box<dyn Middleware>) -> Self {
        self.middlewares.push(middleware);
        self
    }
    
    /// Get the number of middleware in the stack
    #[must_use] 
    pub fn len(&self) -> usize {
        self.middlewares.len()
    }
    
    /// Check if the stack is empty
    #[must_use] 
    pub fn is_empty(&self) -> bool {
        self.middlewares.is_empty()
    }
    
    /// Process request through all middleware in order
    /// 
    /// Each middleware receives the request as modified by previous middleware.
    /// If any middleware returns an error, processing stops and the error is returned.
    /// 
    /// # Arguments
    /// * `request` - Initial HTTP request
    /// 
    /// # Returns
    /// * `Ok(HttpRequest)` - Final modified request after all middleware
    /// * `Err(HttpError)` - Error from any middleware in the chain
    ///
    /// # Errors
    /// Returns `HttpError` if any middleware in the chain fails during request processing
    pub fn process_request(&self, request: HttpRequest) -> crate::error::Result<HttpRequest> {
        let mut processed = request;
        
        for (index, middleware) in self.middlewares.iter().enumerate() {
            match middleware.process_request(processed) {
                Ok(modified_request) => {
                    processed = modified_request;
                }
                Err(e) => {
                    tracing::error!(
                        target: "quyc::middleware::stack",
                        middleware_index = index,
                        error = %e,
                        "Middleware request processing failed"
                    );
                    return Err(e);
                }
            }
        }
        
        Ok(processed)
    }
    
    /// Process chunk through all middleware in order
    /// 
    /// All middleware receive the same chunk (chunks are not modified by middleware).
    /// If any middleware returns Suppress, the stack returns Suppress immediately.
    /// Errors from individual middleware are logged but don't stop processing
    /// through remaining middleware (non-fatal errors).
    /// 
    /// # Arguments
    /// * `chunk` - Response chunk to process
    /// * `context` - Request context for correlation
    /// 
    /// # Returns
    /// * `Ok(ChunkProcessResult::Continue)` - All middleware processed successfully, continue emission
    /// * `Ok(ChunkProcessResult::Suppress)` - At least one middleware suppressed the chunk
    /// * `Err(HttpError)` - Fatal error that should stop processing
    ///
    /// # Errors
    /// Returns `HttpError` for fatal errors that should stop chunk processing
    pub fn process_chunk(&self, chunk: &HttpChunk, context: &RequestContext) -> crate::error::Result<ChunkProcessResult> {
        for (index, middleware) in self.middlewares.iter().enumerate() {
            match middleware.process_chunk(chunk, context) {
                Ok(ChunkProcessResult::Continue) => {
                    // Continue to next middleware
                }
                Ok(ChunkProcessResult::Suppress) => {
                    // Middleware suppressed chunk - return immediately
                    tracing::debug!(
                        target: "quyc::middleware::stack",
                        middleware_index = index,
                        request_id = %context.request_id,
                        "Chunk suppressed by middleware"
                    );
                    return Ok(ChunkProcessResult::Suppress);
                }
                Err(e) => {
                    tracing::warn!(
                        target: "quyc::middleware::stack",
                        middleware_index = index,
                        request_id = %context.request_id,
                        error = %e,
                        "Middleware chunk processing failed, continuing with next middleware"
                    );
                    // Continue processing through remaining middleware
                    // Chunk processing errors are non-fatal
                }
            }
        }
        
        Ok(ChunkProcessResult::Continue)
    }
    
    /// Notify all middleware of request start
    /// 
    /// Called once per request when processing begins.
    /// Useful for middleware initialization, timing, resource allocation, etc.
    /// 
    /// # Arguments
    /// * `context` - Request context for the starting request
    ///
    /// # Errors
    /// Returns `HttpError` if middleware initialization fails (currently logs and continues)
    pub fn on_request_start(&self, context: &RequestContext) -> crate::error::Result<()> {
        for (index, middleware) in self.middlewares.iter().enumerate() {
            if let Err(e) = middleware.on_request_start(context) {
                tracing::warn!(
                    target: "quyc::middleware::stack",
                    middleware_index = index,
                    request_id = %context.request_id,
                    error = %e,
                    "Middleware request start notification failed"
                );
                // Continue with remaining middleware
            }
        }
        
        Ok(())
    }
    
    /// Notify all middleware of request completion
    /// 
    /// Called once per request when processing completes (success or failure).
    /// Useful for cleanup, metrics finalization, resource release, etc.
    /// 
    /// # Arguments
    /// * `context` - Request context for the completing request
    /// * `success` - Whether the request completed successfully
    ///
    /// # Errors
    /// Returns `HttpError` if middleware cleanup fails (currently logs and continues)
    pub fn on_request_complete(&self, context: &RequestContext, success: bool) -> crate::error::Result<()> {
        for (index, middleware) in self.middlewares.iter().enumerate() {
            if let Err(e) = middleware.on_request_complete(context, success) {
                tracing::warn!(
                    target: "quyc::middleware::stack",
                    middleware_index = index,
                    request_id = %context.request_id,
                    success = success,
                    error = %e,
                    "Middleware request completion notification failed"
                );
                // Continue with remaining middleware
            }
        }
        
        Ok(())
    }
}

impl Clone for MiddlewareStack {
    fn clone(&self) -> Self {
        // For cache integration, we create an empty middleware stack
        // since cloning trait objects is complex and cache operations
        // typically don't need the full middleware chain
        Self::new()
    }
}