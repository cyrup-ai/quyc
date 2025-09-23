pub mod auth_method;
pub mod basic_auth;
mod providers;

// Re-export specific types to avoid conflicts
pub use basic_auth::{BasicAuth, basic_auth, decode_basic_auth, encode_basic_auth};
pub use providers::{ApiKey, ApiKeyPlacement, AuthError, AuthProvider, BearerToken};
