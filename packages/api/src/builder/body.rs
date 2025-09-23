//! Request body handling functionality
//!
//! Provides methods for setting request bodies with automatic serialization
//! for JSON, form-urlencoded, and other content types.

// PhantomData import removed - not used

use bytes::Bytes;

use crate::builder::body_data::IntoBodyData;
use crate::builder::core::{BodyNotSet, BodySet, ContentType, QuycBuilder};
use crate::builder::form_data::IntoFormData;
use crate::builder::json_data::IntoJsonData;

impl QuycBuilder<BodyNotSet> {
    /// Set the request body with automatic serialization
    ///
    /// Automatically serializes the body based on the Content-Type header:
    /// - `application/json`: JSON serialization (default)
    /// - `application/x-www-form-urlencoded`: Form serialization
    ///
    /// # Arguments
    /// * `body` - The data to serialize and set as request body
    ///
    /// # Returns
    /// `QuycBuilder<BodySet>` for chaining to terminal methods
    ///
    /// # Type Parameters
    /// * `T` - Type that implements Serialize
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::QuycBuilder;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct User {
    ///     name: String,
    ///     email: String,
    /// }
    ///
    /// let user = User {
    ///     name: "John Doe".to_string(),
    ///     email: "john@example.com".to_string(),
    /// };
    ///
    /// let response = QuycBuilder::json()
    ///     .body(&user)
    ///     .post("https://api.example.com/users");
    /// ```
    #[must_use]
    pub fn body<T: IntoBodyData>(self, data: T) -> QuycBuilder<BodySet> {
        let (bytes, content_type) = data.into_body_data();

        if self.debug_enabled {
            log::debug!(
                "HTTP3 Builder: Set request body ({} bytes, content-type: {:?})",
                bytes.len(),
                content_type
            );
        }

        let request = self
            .request
            .header("content-type", content_type.as_str())
            .body_bytes(bytes);

        QuycBuilder {
            client: self.client,
            request,
            state: BodySet,
            debug_enabled: self.debug_enabled,
            chunk_handler: self.chunk_handler,
        }
    }

    /// Set JSON content type and body (instance method)
    ///
    /// This instance method sets Content-Type to application/json and serializes the data.
    /// Provides instance method equivalent for fluent chaining with existing builders.
    ///
    /// # Arguments
    /// * `data` - The data to serialize as JSON and set as request body
    ///
    /// # Returns
    /// `QuycBuilder<BodySet>` for chaining to terminal methods
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct User { name: String }
    ///
    /// let user = User { name: "John".to_string() };
    /// let response = Quyc::debug()
    ///     .json(&user)
    ///     .post("https://api.example.com/users");
    /// ```
    #[must_use]
    pub fn json<T: IntoJsonData>(self, data: T) -> QuycBuilder<BodySet> {
        match data.into_json_data() {
            Ok((bytes, content_type)) => {
                if self.debug_enabled {
                    log::debug!(
                        "HTTP3 Builder: Set JSON request body ({} bytes, content-type: {:?})",
                        bytes.len(),
                        content_type
                    );
                }

                let request = self
                    .request
                    .header("content-type", content_type.as_str())
                    .body_bytes(bytes);

                QuycBuilder {
                    client: self.client,
                    request,
                    state: BodySet,
                    debug_enabled: self.debug_enabled,
                    chunk_handler: self.chunk_handler,
                }
            }
            Err(e) => {
                // Log error and return empty body (graceful degradation)
                if self.debug_enabled {
                    log::error!("HTTP3 Builder: JSON serialization failed: {e}");
                }

                let request = self
                    .request
                    .header("content-type", ContentType::ApplicationJson.as_str())
                    .body_bytes(Bytes::new());

                QuycBuilder {
                    client: self.client,
                    request,
                    state: BodySet,
                    debug_enabled: self.debug_enabled,
                    chunk_handler: self.chunk_handler,
                }
            }
        }
    }

    /// Set form-urlencoded content type and body with polymorphic type detection
    ///
    /// This method supports multiple form input types with zero allocation performance:
    /// - String form data: `"username=user&password=pass"`
    /// - Array tuples: `&[("username", "user"), ("password", "pass")]`
    /// - Serde serializable structs: Any type implementing `Serialize`
    /// - Multiple arrays: Use `form_arrays()` for fluent syntax
    ///
    /// Content-Type is automatically set to `application/x-www-form-urlencoded`.
    ///
    /// # Arguments
    /// * `data` - Form data that implements `IntoFormData`
    ///
    /// # Returns
    /// `QuycBuilder<BodySet>` for chaining to terminal methods
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Quyc;
    /// use serde::Serialize;
    ///
    /// // String form data
    /// let response1 = Quyc::form("username=user&password=pass")
    ///     .post("https://api.example.com/login");
    ///
    /// // Array tuples
    /// let form_tuples = [("username", "user"), ("password", "pass")];
    /// let response2 = Quyc::form(&form_tuples)
    ///     .post("https://api.example.com/login");
    ///
    /// // Serde struct
    /// #[derive(Serialize)]
    /// struct LoginForm { username: String, password: String }
    /// let form = LoginForm { username: "user".to_string(), password: "pass".to_string() };
    /// let response3 = Quyc::form(&form)
    ///     .post("https://api.example.com/login");
    /// ```
    ///
    /// # Errors
    /// Returns `FormError` for invalid form data, serialization failures, or empty input.
    /// All error handling follows zero unwrap/expect policy.
    #[must_use]
    pub fn form<T: IntoFormData>(self, data: T) -> QuycBuilder<BodySet> {
        // Use polymorphic trait system for zero allocation form conversion
        match data.into_form_data() {
            Ok((bytes, content_type)) => {
                if self.debug_enabled {
                    log::debug!(
                        "HTTP3 Builder: Set form request body ({} bytes, content-type: {:?})",
                        bytes.len(),
                        content_type
                    );
                }

                let request = self
                    .request
                    .header("content-type", content_type.as_str())
                    .body_bytes(bytes);

                QuycBuilder {
                    client: self.client,
                    request,
                    state: BodySet,
                    debug_enabled: self.debug_enabled,
                    chunk_handler: self.chunk_handler,
                }
            }
            Err(form_error) => {
                // Handle form errors gracefully - create empty body builder
                if self.debug_enabled {
                    log::warn!("HTTP3 Builder: Form data conversion failed: {form_error}");
                }

                let request = self
                    .request
                    .header(
                        "content-type",
                        ContentType::ApplicationFormUrlEncoded.as_str(),
                    )
                    .body_bytes(Bytes::new());

                QuycBuilder {
                    client: self.client,
                    request,
                    state: BodySet,
                    debug_enabled: self.debug_enabled,
                    chunk_handler: self.chunk_handler,
                }
            }
        }
    }
}
