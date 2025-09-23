//! Clean Auth builder API
//!
//! Provides ergonomic authentication builders for different auth types:
//! - `Auth::Bearer(token)` for Bearer token authentication
//! - `Auth::Basic(user, pass)` for Basic authentication  
//! - `Auth::XApiKey(key)` for X-API-Key header authentication

/// Clean Auth builder types for ergonomic authentication
pub struct Auth;

impl Auth {
    /// Create Bearer token authentication
    ///
    /// # Arguments
    /// * `token` - The bearer token string
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::{Quyc, Auth};
    ///
    /// let response = Quyc::json(data)
    ///     .auth(Auth::Bearer("sk-1234567890abcdef"))
    ///     .post("https://api.openai.com/v1/chat/completions");
    /// ```
    #[must_use]
    pub fn bearer(token: impl Into<String>) -> quyc_client::auth::BearerToken {
        quyc_client::auth::BearerToken::new(token.into())
    }

    /// Create Basic authentication
    ///
    /// # Arguments
    /// * `username` - The username
    /// * `password` - The password (optional)
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::{Quyc, Auth};
    ///
    /// // With password
    /// let response = Quyc::json(payload)
    ///     .auth(Auth::Basic("username", Some("password")))
    ///     .put("https://api.example.com/resource");
    ///
    /// // Username only
    /// let response = Quyc::json(payload)
    ///     .auth(Auth::Basic("readonly_user", None))
    ///     .get("https://api.example.com/public");
    /// ```
    #[must_use]
    pub fn basic(
        username: impl Into<String>,
        password: Option<impl Into<String>>,
    ) -> quyc_client::auth::BasicAuth {
        quyc_client::auth::BasicAuth::new(username.into(), password.map(std::convert::Into::into))
    }

    /// Create X-API-Key header authentication
    ///
    /// # Arguments
    /// * `key` - The API key string
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::{Quyc, Auth};
    ///
    /// let response = Quyc::json(data)
    ///     .auth(Auth::XApiKey("your-api-key-12345"))
    ///     .post("https://api.example.com/v1/data");
    /// ```
    #[must_use]
    pub fn x_api_key(key: impl Into<String>) -> quyc_client::auth::ApiKey {
        quyc_client::auth::ApiKey::new(
            key.into(),
            quyc_client::auth::ApiKeyPlacement::Header("X-API-Key".to_string()),
        )
    }
}
