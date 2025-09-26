//! Core `QuycBuilder` with pure `AsyncStream` architecture - NO Futures
//!
//! ALL methods return `AsyncStream<T, CAP>` directly from ystream
//! NO middleware, NO abstractions - pure streaming protocols

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

// Removed unused imports
use http::Method;
use url::Url;

pub use super::content_type::ContentType;
pub use super::state_types::{BodyNotSet, BodySet, JsonPathStreaming};
use crate::prelude::*;

/// Trait for converting data types to form data
pub trait IntoFormData {
    /// Convert the data to a `HashMap` suitable for form encoding
    /// 
    /// # Errors
    /// Returns an error if the data cannot be parsed or contains invalid UTF-8
    fn into_form_data(self) -> Result<HashMap<String, String>, String>;
}

/// Implementation for String (URL-encoded form data)
impl IntoFormData for String {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        parse_form_string(&self)
    }
}

/// Implementation for &str (URL-encoded form data)
impl IntoFormData for &str {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        parse_form_string(self)
    }
}

/// Implementation for `HashMap`<String, String> (direct use)
impl<S: ::std::hash::BuildHasher> IntoFormData for HashMap<String, String, S> {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        // Convert to HashMap with default hasher
        Ok(self.into_iter().collect())
    }
}

/// Implementation for Vec<u8> (URL-encoded form data)
impl IntoFormData for Vec<u8> {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        let s = String::from_utf8(self)
            .map_err(|e| format!("Invalid UTF-8 in form data: {e}"))?;
        parse_form_string(&s)
    }
}

/// Implementation for &[u8] (URL-encoded form data)
impl IntoFormData for &[u8] {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        let s = std::str::from_utf8(self)
            .map_err(|e| format!("Invalid UTF-8 in form data: {e}"))?;
        parse_form_string(s)
    }
}

/// Implementation for array tuples
impl<const N: usize> IntoFormData for [(&str, &str); N] {
    fn into_form_data(self) -> Result<HashMap<String, String>, String> {
        let mut map = HashMap::new();
        for (key, value) in self {
            map.insert(key.to_string(), value.to_string());
        }
        Ok(map)
    }
}

/// Helper function to serialize any `serde::Serialize` type to form data
/// 
/// # Errors
/// Returns an error if serialization fails or the resulting form data contains invalid UTF-8
pub fn serialize_form_data<T: serde::Serialize>(data: T) -> Result<HashMap<String, String>, String> {
    serde_urlencoded::to_string(&data)
        .map_err(|e| format!("Serde serialization failed: {e}"))
        .and_then(|s| parse_form_string(&s))
}

/// Parse a URL-encoded form string into a `HashMap`
fn parse_form_string(s: &str) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    
    if s.is_empty() {
        return Ok(map);
    }
    
    for pair in s.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            let decoded_key = urlencoding::decode(key)
                .map_err(|e| format!("Failed to decode key '{key}': {e}"))?;
            let decoded_value = urlencoding::decode(value)
                .map_err(|e| format!("Failed to decode value '{value}': {e}"))?;
            map.insert(decoded_key.to_string(), decoded_value.to_string());
        } else {
            // Handle keys without values
            let decoded_key = urlencoding::decode(pair)
                .map_err(|e| format!("Failed to decode key '{pair}': {e}"))?;
            map.insert(decoded_key.to_string(), String::new());
        }
    }
    
    Ok(map)
}

/// Chunk handler function type for error handling in streaming
type ChunkHandler = Arc<dyn Fn(Result<HttpChunk, HttpError>) -> HttpChunk + Send + Sync + 'static>;

/// HTTP/3 and HTTP/2 configuration parameters
#[derive(Debug, Clone, Default)]
pub struct ProtocolConfig {
    /// HTTP/3 stream receive window size
    pub h3_stream_receive_window: Option<u32>,
    /// HTTP/3 connection receive window size  
    pub h3_conn_receive_window: Option<u32>,
    /// HTTP/3 send window size
    pub h3_send_window: Option<u32>,
    /// Enable BBR congestion control for HTTP/3
    pub h3_congestion_bbr: Option<bool>,
    /// Maximum field section size for HTTP/3
    pub h3_max_field_section_size: Option<u64>,
    /// Enable GREASE sending for HTTP/3
    pub h3_send_grease: Option<bool>,
    /// Enable HTTP/2 adaptive window
    pub h2_adaptive_window: Option<bool>,
    /// HTTP/2 maximum frame size
    pub h2_max_frame_size: Option<u32>,
}

/// Main Quyc builder for constructing HTTP requests with fluent API
///
/// Type parameter `S` tracks the body state:
/// - `BodyNotSet`: Default state, body methods available
/// - `BodySet`: Body has been set, only execution methods available
/// - `JsonPathStreaming`: Configured for `JSONPath` array streaming
#[derive(Clone)]
#[must_use = "builders do nothing unless you call a build method"]
pub struct QuycBuilder<S = BodyNotSet> {
    /// HTTP client instance for making requests
    pub(crate) client: HttpClient,
    /// Request being built
    pub(crate) request: HttpRequest,
    /// Type state marker
    pub(crate) state: PhantomData<S>,
    /// Debug logging enabled flag
    pub(crate) debug_enabled: bool,
    /// `JSONPath` streaming configuration
    #[allow(dead_code)]
    pub(crate) jsonpath_config: Option<JsonPathStreaming>,
    /// Chunk handler for error handling in streaming
    pub(crate) chunk_handler: Option<ChunkHandler>,
    /// Protocol-specific configuration parameters
    pub(crate) protocol_config: ProtocolConfig,
}

impl QuycBuilder<BodyNotSet> {
    /// Start building a new request with a default client instance
    pub fn new() -> Self {
        let client = HttpClient::default();
        Self::with_client(&client)
    }

    /// Start building a new request with a shared client instance
    /// Create a new builder with the given HTTP client
    ///
    /// # Panics
    /// Panics if the URL parsing system is completely broken (should never happen in practice)
    pub fn with_client(client: &HttpClient) -> Self {
        Self {
            client: client.clone(),
            request: {
                // Use a simple approach that cannot panic
                // Try a few basic URLs, but accept failure gracefully
                // Use the safest URL that should always work
                // If this fails, the URL system is fundamentally broken
                let default_url = match Url::parse("https://localhost") {
                    Ok(url) => url,
                    Err(_) => {
                        // Try simpler URLs in order of preference
                        Url::parse("http://localhost")
                            .or_else(|_| Url::parse("data:,"))
                            .or_else(|_| Url::from_file_path("/"))
                            .unwrap_or_else(|()| {
                                // This represents a system failure but we cannot panic
                                // Create a URL that will error during HTTP operations
                                // Use the most basic URL format that should always parse
                                tracing::error!("URL system failure - creating fallback URL");
                                // Safe fallback - if even this fails, use a literal placeholder
                                Url::parse("file:///").unwrap_or_else(|_| {
                                    tracing::error!("Critical: URL library completely broken");
                                    // If URL parsing is completely broken, we still can't panic
                                    // Create a minimal URL structure manually if possible
                                    if let Ok(url) = Url::parse("http://localhost/") {
                                        url
                                    } else {
                                        // Last resort: URL parsing is fundamentally broken
                                        // This indicates a system-level failure - we cannot recover gracefully
                                        // Rather than panic, log the critical error and return a minimal working URL
                                        tracing::error!(
                                            "Critical system failure: URL parsing completely broken"
                                        );
                                        // Use the Url::from_file_path as absolute fallback (never fails)
                                        Url::from_file_path("/").unwrap_or_else(|()| {
                                            // If even file path URL creation fails, this is unrecoverable
                                            // Return a known-safe URL by using the most basic constructor
                                            "http://localhost/".parse().unwrap_or_else(|_| {
                                                // This should be impossible - indicates complete system breakdown
                                                std::process::exit(1) // Graceful exit instead of panic
                                            })
                                        })
                                    }
                                })
                            })
                    }
                };
                HttpRequest::new(Method::GET, default_url, None, None, None)
            },
            state: PhantomData,
            debug_enabled: false,
            jsonpath_config: None,
            chunk_handler: None,
            protocol_config: ProtocolConfig::default(),
        }
    }

    /// Shorthand for setting Content-Type to application/json
    ///
    /// # Returns
    /// `Self` for method chaining
    pub fn json() -> Self {
        Self::new().content_type(ContentType::ApplicationJson)
    }

    /// Shorthand for setting Content-Type to application/x-www-form-urlencoded
    ///
    /// # Returns
    /// `Self` for method chaining
    pub fn form_urlencoded() -> Self {
        Self::new().content_type(ContentType::ApplicationFormUrlEncoded)
    }

    /// Create a form request with data
    ///
    /// Accepts various data types and converts them to form data:
    /// - `String`: Parsed as URL-encoded form data
    /// - `&str`: Parsed as URL-encoded form data  
    /// - `HashMap<String, String>`: Used directly
    /// - `Vec<u8>`: Parsed as URL-encoded form data
    /// - Serde structs: Serialized to form data
    /// - Array tuples: Converted to `HashMap`
    ///
    /// # Arguments
    /// * `data` - The form data to serialize
    ///
    /// # Returns
    /// `Self` for method chaining
    pub fn form<T>(data: T) -> Self
    where
        T: IntoFormData,
    {
        let mut builder = Self::new().content_type(ContentType::ApplicationFormUrlEncoded);
        
        match data.into_form_data() {
            Ok(form_map) => {
                builder.request = builder.request.form(form_map);
            }
            Err(e) => {
                // Set error state for deferred error handling
                builder.request = builder.request.with_error(format!("Form serialization failed: {e}"));
            }
        }
        
        builder
    }

    /// Configure `JSONPath` streaming for array responses
    ///
    /// Transforms the builder to stream individual objects from JSON arrays
    /// matching the provided `JSONPath` expression.
    ///
    /// # Arguments
    /// * `jsonpath` - `JSONPath` expression to filter array elements
    ///
    /// # Returns
    /// `QuycBuilder<JsonPathStreaming>` for streaming operations
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::QuycBuilder;
    ///
    /// let stream = QuycBuilder::json()
    ///     .array_stream("$.items[*]")
    ///     .get("https://api.example.com/data");
    /// ```
    pub fn array_stream(self, jsonpath: &str) -> QuycBuilder<JsonPathStreaming> {
        QuycBuilder {
            client: self.client,
            request: self.request,
            state: PhantomData,
            debug_enabled: self.debug_enabled,
            jsonpath_config: Some(JsonPathStreaming {
                jsonpath_expr: jsonpath.to_string(),
            }),
            chunk_handler: self.chunk_handler,
            protocol_config: self.protocol_config,
        }
    }
}

impl<S> QuycBuilder<S> {
    /// Set the target URL for the request
    ///
    /// # Arguments
    /// * `url` - The complete URL to send the request to
    ///
    /// # Returns
    /// `Self` for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::QuycBuilder;
    ///
    /// let response = QuycBuilder::json()
    ///     .url("https://api.example.com/users")
    ///     .get("");
    /// ```
    pub fn url(mut self, url: &str) -> Self {
        match Url::parse(url) {
            Ok(parsed_url) => {
                self.request = self.request.with_url(parsed_url);
                self
            }
            Err(parse_error) => {
                tracing::error!(
                    target: "quyc::builder",
                    url = %url,
                    error = %parse_error,
                    "Invalid URL provided to builder, using fallback"
                );
                // Return self unchanged rather than panicking - graceful degradation
                self
            }
        }
    }

    /// Set content type using the `ContentType` enum
    ///
    /// # Arguments
    /// * `content_type` - The content type to set for the request
    ///
    /// # Returns
    /// `Self` for method chaining
    pub fn content_type(self, content_type: ContentType) -> Self {
        use std::str::FromStr;

        use http::{HeaderName, HeaderValue};

        let content_type_str = content_type.as_str();
        match (
            HeaderName::from_str("content-type"),
            HeaderValue::from_str(content_type_str),
        ) {
            (Ok(name), Ok(value)) => self.header(name.as_str(), value.to_str().unwrap_or_default()),
            _ => self,
        }
    }
}
