//! Internal proxy matcher and intercepted types
//!
//! This module contains the internal types used by the HTTP client
//! for proxy matching and connection interception, decomposed into
//! logical modules for maintainability and clarity.

mod intercepted;
mod matcher;
mod proxy_scheme;

// Re-export the main types for public API compatibility
pub use intercepted::Intercepted;
#[allow(unused_imports)]
pub(crate) use matcher::Matcher;
pub use proxy_scheme::ProxyScheme;
