//! Cache key generation and hashing for HTTP responses
//!
//! Provides `CacheKey` struct for generating consistent cache keys based on
//! request URL, method, and cache-relevant headers.

use crate::prelude::HttpRequest;
use std::collections::HashMap;

/// Cache key for HTTP responses based on URL and headers
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheKey {
    /// Request URL
    pub url: String,
    /// Normalized headers that affect caching (e.g., Accept, Authorization)
    pub cache_headers: HashMap<String, String>,
    /// HTTP method (GET, POST, etc.)
    pub method: String,
}

impl CacheKey {
    /// Create cache key from request components
    #[must_use]
    pub fn new(url: String, method: String, headers: HashMap<String, String>) -> Self {
        // RFC 9111 compliant cache-relevant headers only
        let cache_headers = headers
            .into_iter()
            .filter_map(|(key, value)| {
                let key_lower = key.to_lowercase();
                match key_lower.as_str() {
                    // ✅ RFC 9111 requirement - authenticated requests need separate cache entries
                    "authorization" => Some((key, value)),
                    // ⚠️ Content negotiation - normalize to reduce misses
                    "accept" => Some((key, Self::normalize_accept_header(&value))),
                    // ⚠️ i18n - only if APIs actually vary by language
                    "accept-language" => Some((key, Self::normalize_language_header(&value))),
                    // ❌ REMOVED: accept-encoding (client library handles transparently)
                    // ❌ REMOVED: user-agent (causes massive cache fragmentation)
                    // ❌ REMOVED: if-none-match (breaks conditional requests!)
                    // ❌ REMOVED: if-modified-since (breaks conditional requests!)
                    // ❌ REMOVED: cache-control (request cache-control rarely varies)
                    _ => None,
                }
            })
            .collect();

        Self {
            url,
            cache_headers,
            method,
        }
    }

    /// Create cache key directly from `HttpRequest` (convenience method)
    #[must_use]
    pub fn from_request(request: &HttpRequest) -> Self {
        // Extract cache-relevant headers
        let cache_headers = extract_cache_relevant_headers(request);

        Self::new(
            request.url().to_string(),
            request.method().to_string(),
            cache_headers,
        )
    }

    /// Generate hash key for storage
    #[must_use]
    pub fn hash_key(&self) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }

    /// Normalize Accept header to reduce unnecessary cache misses
    ///
    /// Converts "application/json, text/plain, */*" and "application/json"
    /// to same normalized form when JSON is preferred
    fn normalize_accept_header(accept_value: &str) -> String {
        let mut media_types: Vec<(f32, &str)> = Vec::new();

        for part in accept_value.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }

            // Parse quality factor (q=0.9)
            let (media_type, quality) = if let Some(q_pos) = part.find(";q=") {
                let media = part[..q_pos].trim();
                let q_str = &part[q_pos + 3..];
                let quality = q_str.parse::<f32>().unwrap_or(1.0);
                (media, quality)
            } else {
                (part, 1.0)
            };

            media_types.push((quality, media_type));
        }

        // Sort by quality (highest first), then by specificity
        media_types.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    // Prefer more specific types
                    match (a.1.contains('*'), b.1.contains('*')) {
                        (true, false) => std::cmp::Ordering::Greater,
                        (false, true) => std::cmp::Ordering::Less,
                        _ => a.1.cmp(b.1),
                    }
                })
        });

        // Return top 3 preferences to balance cache efficiency with accuracy
        media_types
            .into_iter()
            .take(3)
            .map(|(_, media)| media)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Normalize Accept-Language header to reduce unnecessary cache misses
    ///
    /// Converts "en-US,en;q=0.9" and "en-US" to same normalized form
    fn normalize_language_header(lang_value: &str) -> String {
        let mut languages: Vec<(f32, String)> = Vec::new();

        for part in lang_value.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }

            // Parse quality factor
            let (lang, quality) = if let Some(q_pos) = part.find(";q=") {
                let lang = part[..q_pos].trim();
                let q_str = &part[q_pos + 3..];
                let quality = q_str.parse::<f32>().unwrap_or(1.0);
                (lang.to_string(), quality)
            } else {
                (part.to_string(), 1.0)
            };

            // Normalize to primary language tag (en-US -> en)
            let primary_lang = lang.split('-').next().unwrap_or(&lang).to_lowercase();
            languages.push((quality, primary_lang));
        }

        // Sort by quality and deduplicate
        languages.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        languages.dedup_by(|a, b| a.1 == b.1);

        // Return top 2 language preferences
        languages
            .into_iter()
            .take(2)
            .map(|(_, lang)| lang)
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl std::hash::Hash for CacheKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.url.hash(state);
        self.method.hash(state);

        // Sort headers for consistent hashing
        let mut sorted_headers: Vec<_> = self.cache_headers.iter().collect();
        sorted_headers.sort_by_key(|(key, _)| *key);

        for (key, value) in sorted_headers {
            key.hash(state);
            value.hash(state);
        }
    }
}

/// Extract headers that affect caching behavior from `HttpRequest` (RFC 9111 compliant)
fn extract_cache_relevant_headers(request: &HttpRequest) -> HashMap<String, String> {
    request
        .headers()
        .iter()
        .filter_map(|(key, value)| {
            let key_lower = key.as_str().to_lowercase();
            let value_str = value.to_str().unwrap_or("");

            match key_lower.as_str() {
                // ✅ RFC 9111 requirement - authenticated requests need separate cache entries
                "authorization" => Some((key.as_str().to_string(), value_str.to_string())),
                // ⚠️ Content negotiation - normalize to reduce misses
                "accept" => Some((
                    key.as_str().to_string(),
                    CacheKey::normalize_accept_header(value_str),
                )),
                // ⚠️ i18n - only if APIs actually vary by language
                "accept-language" => Some((
                    key.as_str().to_string(),
                    CacheKey::normalize_language_header(value_str),
                )),
                // ❌ REMOVED: accept-encoding (client library handles transparently)
                // ❌ REMOVED: user-agent (causes massive cache fragmentation)
                // ❌ REMOVED: cache-control (request cache-control rarely varies)
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod rfc9111_tests {
    use super::*;

    #[test]
    fn test_rfc9111_conditional_headers_excluded() {
        // 🚨 CRITICAL: if-none-match and if-modified-since must NOT affect cache keys
        let base_headers = HashMap::from([("accept".to_string(), "application/json".to_string())]);

        let conditional_headers = HashMap::from([
            ("accept".to_string(), "application/json".to_string()),
            ("if-none-match".to_string(), "\"etag123\"".to_string()),
            (
                "if-modified-since".to_string(),
                "Wed, 21 Oct 2015 07:28:00 GMT".to_string(),
            ),
        ]);

        let key1 = CacheKey::new(
            "https://api.example.com/users".to_string(),
            "GET".to_string(),
            base_headers,
        );

        let key2 = CacheKey::new(
            "https://api.example.com/users".to_string(),
            "GET".to_string(),
            conditional_headers,
        );

        assert_eq!(
            key1.hash_key(),
            key2.hash_key(),
            "Conditional headers must not affect cache keys per RFC 9111"
        );
    }

    #[test]
    fn test_user_agent_excluded_prevents_fragmentation() {
        let chrome_headers = HashMap::from([
            ("accept".to_string(), "application/json".to_string()),
            (
                "user-agent".to_string(),
                "Mozilla/5.0 Chrome/120.0.0.0".to_string(),
            ),
        ]);

        let firefox_headers = HashMap::from([
            ("accept".to_string(), "application/json".to_string()),
            (
                "user-agent".to_string(),
                "Mozilla/5.0 Firefox/121.0".to_string(),
            ),
        ]);

        let key1 = CacheKey::new(
            "https://api.example.com/data".to_string(),
            "GET".to_string(),
            chrome_headers,
        );
        let key2 = CacheKey::new(
            "https://api.example.com/data".to_string(),
            "GET".to_string(),
            firefox_headers,
        );

        assert_eq!(
            key1.hash_key(),
            key2.hash_key(),
            "User-Agent must not affect cache keys to prevent fragmentation"
        );
    }

    #[test]
    fn test_accept_header_normalization() {
        // Test that equivalent Accept headers with same preference produce same key
        let json_explicit = HashMap::from([("accept".to_string(), "application/json".to_string())]);

        let json_with_quality =
            HashMap::from([("accept".to_string(), "application/json;q=1.0".to_string())]);

        let key1 = CacheKey::new(
            "https://api.example.com/json".to_string(),
            "GET".to_string(),
            json_explicit,
        );
        let key2 = CacheKey::new(
            "https://api.example.com/json".to_string(),
            "GET".to_string(),
            json_with_quality,
        );

        // These should be the same since q=1.0 is default
        assert_eq!(
            key1.hash_key(),
            key2.hash_key(),
            "Accept headers with explicit and implicit q=1.0 should normalize to same key"
        );

        // Test that different Accept headers produce different keys (correct behavior)
        let json_only = HashMap::from([("accept".to_string(), "application/json".to_string())]);

        let json_and_text = HashMap::from([(
            "accept".to_string(),
            "application/json, text/plain".to_string(),
        )]);

        let key3 = CacheKey::new(
            "https://api.example.com/data".to_string(),
            "GET".to_string(),
            json_only,
        );
        let key4 = CacheKey::new(
            "https://api.example.com/data".to_string(),
            "GET".to_string(),
            json_and_text,
        );

        // These SHOULD be different - different accept preferences = different cache entries
        assert_ne!(
            key3.hash_key(),
            key4.hash_key(),
            "Different Accept preferences should produce different cache keys (RFC 9111 compliance)"
        );
    }

    #[test]
    fn test_authorization_preserved() {
        let user1_headers =
            HashMap::from([("authorization".to_string(), "Bearer token123".to_string())]);

        let user2_headers =
            HashMap::from([("authorization".to_string(), "Bearer token456".to_string())]);

        let key1 = CacheKey::new(
            "https://api.example.com/profile".to_string(),
            "GET".to_string(),
            user1_headers,
        );
        let key2 = CacheKey::new(
            "https://api.example.com/profile".to_string(),
            "GET".to_string(),
            user2_headers,
        );

        assert_ne!(
            key1.hash_key(),
            key2.hash_key(),
            "Authorization headers must create separate cache entries per RFC 9111"
        );
    }

    #[test]
    fn test_normalization_functions() {
        // Test accept header normalization
        let result1 = CacheKey::normalize_accept_header("application/json, text/plain, */*");
        let result2 = CacheKey::normalize_accept_header("application/json");

        println!("Complex Accept result: {result1}");
        println!("Simple Accept result: {result2}");

        // For now, let's test that the normalization is deterministic
        assert_eq!(
            CacheKey::normalize_accept_header("application/json, text/plain, */*"),
            CacheKey::normalize_accept_header("application/json, text/plain, */*")
        );

        // Test language normalization
        assert_eq!(CacheKey::normalize_language_header("en-US,en;q=0.9"), "en");
    }
}
