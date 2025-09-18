//! Authentication methods for HTTP requests
//!
//! Provides unified authentication method for setting all authentication types
//! through the `AuthMethod` system.

use crate::builder::core::QuycBuilder;

impl<S> QuycBuilder<S> {
    /// Set authentication using unified `AuthMethod` system
    ///
    /// Supports Bearer tokens, API keys, and Basic authentication through
    /// a single, consistent interface with proper error handling.
    ///
    /// # Arguments
    /// * `auth_method` - Authentication method (Bearer, `ApiKey`, or Basic)
    ///
    /// # Returns
    /// `Self` for method chaining
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::{QuycBuilder, AuthMethod};
    ///
    /// // Bearer token auth
    /// let response = QuycBuilder::json()
    ///     .auth(AuthMethod::bearer_token("your-token"))
    ///     .get("https://api.example.com/protected");
    ///
    /// // API key auth (header)
    /// let response = QuycBuilder::json()
    ///     .auth(AuthMethod::api_key("your-key"))
    ///     .get("https://api.example.com/protected");
    ///
    /// // Basic auth
    /// let response = QuycBuilder::json()
    ///     .auth(AuthMethod::basic_auth("user", Some("pass")))
    ///     .get("https://api.example.com/protected");
    /// ```
    #[must_use]
    pub fn auth(mut self, auth_method: &impl quyc_client::auth::AuthProvider) -> Self {
        // Apply authentication using the AuthProvider trait
        let mut headers = http::HeaderMap::new();
        if let Err(e) = auth_method.apply_auth(&mut headers) {
            // Log error but continue - graceful degradation
            log::warn!("Failed to apply authentication: {e}");
            return self;
        }
        
        // Add headers to request
        for (key, value) in headers {
            if let Some(key) = key {
                self.request = self.request.header(key, value);
            }
        }
        
        // Apply URL authentication if needed (for query params)
        let mut url = self.request.url().clone();
        if let Err(e) = auth_method.apply_url_auth(&mut url) {
            log::warn!("Failed to apply URL authentication: {e}");
        } else {
            self.request = self.request.with_url(url);
        }
        
        self
    }


}