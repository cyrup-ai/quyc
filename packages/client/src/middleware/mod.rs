//! Middleware system for cross-cutting HTTP request/response processing
//!
//! This module provides a flexible middleware system that operates at two key
//! inflection points in HTTP processing:
//!
//! 1. **Request Processing** - Modify requests before execution
//!    - Add authentication headers
//!    - Add cache validation headers  
//!    - Modify request parameters
//!    - Add tracking/correlation IDs
//!
//! 2. **Chunk Processing** - Process response chunks as they're emitted
//!    - Cache response data
//!    - Log response metrics
//!    - Transform response data
//!    - Collect analytics
//!
//! The middleware system is designed to work with owned data at emission points
//! in the protocol adapters, avoiding the stream consumption issues that plague
//! traditional middleware approaches.
//!
//! # Architecture
//!
//! ```text
//! Request → [Middleware Stack] → Protocol Adapter → Network
//!                                      ↓
//! User ← [Middleware Stack] ← Response Chunks ← Network
//! ```
//!
//! # Example Usage
//!
//! ```rust
//! use crate::middleware::{MiddlewareStack, CacheMiddleware};
//!
//! let middleware_stack = MiddlewareStack::new()
//!     .add(CacheMiddleware::new(true))
//!     .add(LoggingMiddleware::new());
//!
//! // In protocol adapter:
//! let processed_request = middleware_stack.process_request(request)?;
//! // ... execute request ...
//! middleware_stack.process_chunk(&chunk, &context)?;
//! ```

pub mod cache;
pub mod core;
pub mod stack;

// Re-export main types for convenience
pub use crate::http::response::types::HttpChunk;
pub use cache::CacheMiddleware;
pub use core::{ChunkProcessResult, Middleware, Protocol, RequestContext};
pub use stack::MiddlewareStack;
