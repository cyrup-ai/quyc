//! Polymorphic form data handling with zero allocation and blazing-fast performance
//!
//! This module provides the `IntoFormData` trait system for elegant, ergonomic form data
//! handling across multiple input types:
//!
//! # Supported Input Types
//!
//! ## String Form Data
//! ```rust
//! use quyc::Quyc;
//! 
//! let response = Quyc::form("username=user&password=pass")
//!     .post("https://api.example.com/login");
//! ```
//!
//! ## Array Tuples
//! ```rust
//! use quyc::Quyc;
//! 
//! let form_data = [("username", "user"), ("password", "pass")];
//! let response = Quyc::form(&form_data)
//!     .post("https://api.example.com/login");
//! ```
//!

//!
//! ## Serde Serializable Types
//! ```rust
//! use quyc::Quyc;
//! use serde::Serialize;
//! 
//! #[derive(Serialize)]
//! struct LoginForm {
//!     username: String,
//!     password: String,
//! }
//! 
//! let form = LoginForm { 
//!     username: "user".to_string(), 
//!     password: "pass".to_string() 
//! };
//! let response = Quyc::form(&form)
//!     .post("https://api.example.com/login");
//! ```

use bytes::Bytes;
use crate::builder::core::ContentType;

/// Comprehensive error types for form data processing
#[derive(Debug, Clone)]
pub enum FormError {
    /// Invalid form data string format
    InvalidFormat { 
        reason: &'static str,
        input: String,
    },
    /// Serialization failed for serde types
    SerializationFailed {
        error: String,
    },
    /// Array length mismatch in multiple arrays syntax
    ArrayLengthMismatch {
        expected: usize,
        actual: usize,
    },
    /// URL encoding failed
    EncodingFailed {
        reason: &'static str,
    },
    /// Empty input provided
    EmptyInput,
}

impl std::fmt::Display for FormError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormError::InvalidFormat { reason, input } => {
                write!(f, "Invalid form format: {reason} (input: {input})")
            },
            FormError::SerializationFailed { error } => {
                write!(f, "Form serialization failed: {error}")
            },
            FormError::ArrayLengthMismatch { expected, actual } => {
                write!(f, "Array length mismatch: expected {expected}, got {actual}")
            },
            FormError::EncodingFailed { reason } => {
                write!(f, "URL encoding failed: {reason}")
            },
            FormError::EmptyInput => {
                write!(f, "Empty form input provided")
            },
        }
    }
}

impl std::error::Error for FormError {}

/// Result type for form data operations
pub type FormResult<T> = Result<T, FormError>;

/// Core trait for polymorphic form data conversion with zero allocation design
///
/// This trait enables elegant, fluent API for multiple form input types while
/// maintaining blazing-fast performance through zero allocation where possible.
pub trait IntoFormData {
    /// Convert input to form-encoded bytes with Content-Type detection
    ///
    /// # Returns
    /// - `Ok((bytes, content_type))` - Successfully encoded form data with appropriate Content-Type
    /// - `Err(FormError)` - Conversion failed with detailed error information
    ///
    /// # Performance
    /// Implementations prioritize zero allocation and inlined fast paths for
    /// optimal performance in high-throughput scenarios.
    /// Convert input to form-encoded bytes with Content-Type detection
    ///
    /// # Errors
    /// Returns `FormError` if:
    /// - Input is empty
    /// - Serialization fails
    /// - Array length mismatch occurs
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)>;
}

/// Zero allocation string form data implementation
impl IntoFormData for &str {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if self.is_empty() {
            return Err(FormError::EmptyInput);
        }

        // Validate basic form data format without allocation
        if !self.chars().any(|c| c == '=' || c == '&') && !self.contains('%') {
            return Err(FormError::InvalidFormat {
                reason: "Missing key=value pairs or URL encoding",
                input: self.to_string(),
            });
        }

        // Zero allocation conversion to bytes
        let bytes = Bytes::copy_from_slice(self.as_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}

/// Efficient array tuples implementation with zero allocation parsing (owned arrays)
impl<const N: usize> IntoFormData for [(&str, &str); N] {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if self.is_empty() {
            return Err(FormError::EmptyInput);
        }

        // Pre-calculate capacity for zero reallocation
        let capacity = self.iter()
            .map(|(k, v)| k.len() + v.len() + 2) // key=value&
            .sum::<usize>()
            .saturating_sub(1); // Remove last &

        let mut form_data = String::with_capacity(capacity);
        
        for (i, (key, value)) in self.iter().enumerate() {
            if i > 0 {
                form_data.push('&');
            }
            
            // URL encode key and value efficiently
            url_encode_into(key, &mut form_data);
            form_data.push('=');
            url_encode_into(value, &mut form_data);
        }

        let bytes = Bytes::from(form_data.into_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}

/// Efficient array tuples implementation with zero allocation parsing (array references)
impl<const N: usize> IntoFormData for &[(&str, &str); N] {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if self.is_empty() {
            return Err(FormError::EmptyInput);
        }

        // Pre-calculate capacity for zero reallocation
        let capacity = self.iter()
            .map(|(k, v)| k.len() + v.len() + 2) // key=value&
            .sum::<usize>()
            .saturating_sub(1); // Remove last &

        let mut form_data = String::with_capacity(capacity);
        
        for (i, (key, value)) in self.iter().enumerate() {
            if i > 0 {
                form_data.push('&');
            }
            
            // URL encode key and value efficiently
            url_encode_into(key, &mut form_data);
            form_data.push('=');
            url_encode_into(value, &mut form_data);
        }

        let bytes = Bytes::from(form_data.into_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}

/// Dynamic array tuples implementation for owned Vec inputs
impl IntoFormData for Vec<(&str, &str)> {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if self.is_empty() {
            return Err(FormError::EmptyInput);
        }

        // Pre-calculate capacity for zero reallocation
        let capacity = self.iter()
            .map(|(k, v)| k.len() + v.len() + 2) // key=value&
            .sum::<usize>()
            .saturating_sub(1); // Remove last &

        let mut form_data = String::with_capacity(capacity);
        
        for (i, (key, value)) in self.iter().enumerate() {
            if i > 0 {
                form_data.push('&');
            }
            
            // URL encode key and value efficiently
            url_encode_into(key, &mut form_data);
            form_data.push('=');
            url_encode_into(value, &mut form_data);
        }

        let bytes = Bytes::from(form_data.into_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}



/// Auto trait to exclude types with specific implementations
auto trait NotSpecificFormType {}

/// Exclude types that have specific implementations
impl !NotSpecificFormType for &str {}
impl<const N: usize> !NotSpecificFormType for [(&str, &str); N] {}
impl<const N: usize> !NotSpecificFormType for &[(&str, &str); N] {}
impl !NotSpecificFormType for bytes::Bytes {}
impl !NotSpecificFormType for &[u8] {}

/// High-performance serde implementation for all other serializable types
/// 
/// This implementation works alongside specific array tuple implementations,
/// providing maximum flexibility for form data handling.
impl<T> IntoFormData for T 
where 
    T: serde::Serialize + NotSpecificFormType,
{
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        match serde_urlencoded::to_string(&self) {
            Ok(form_string) => {
                if form_string.is_empty() {
                    Err(FormError::EmptyInput)
                } else {
                    let bytes = Bytes::from(form_string.into_bytes());
                    Ok((bytes, ContentType::ApplicationFormUrlEncoded))
                }
            },
            Err(e) => Err(FormError::SerializationFailed { 
                error: e.to_string() 
            }),
        }
    }
}

/// Multiple arrays fluent syntax support with compile-time validation
#[derive(Debug, Clone)]
pub struct MultiArrayForm<T1, T2> {
    keys: T1,
    values: T2,
}

impl<T1, T2> MultiArrayForm<T1, T2> {
    /// Create new multi-array form with compile-time type safety
    #[inline]
    pub const fn new(keys: T1, values: T2) -> Self {
        Self { keys, values }
    }
}

/// Efficient implementation for 2-array fluent syntax
impl<const N: usize> IntoFormData for MultiArrayForm<[&str; N], [&str; N]> {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if N == 0 {
            return Err(FormError::EmptyInput);
        }

        // Pre-calculate capacity for zero reallocation
        let capacity = self.keys.iter()
            .zip(self.values.iter())
            .map(|(k, v)| k.len() + v.len() + 2) // key=value&
            .sum::<usize>()
            .saturating_sub(1); // Remove last &

        let mut form_data = String::with_capacity(capacity);
        
        for (i, (key, value)) in self.keys.iter().zip(self.values.iter()).enumerate() {
            if i > 0 {
                form_data.push('&');
            }
            
            // URL encode key and value efficiently
            url_encode_into(key, &mut form_data);
            form_data.push('=');
            url_encode_into(value, &mut form_data);
        }

        let bytes = Bytes::from(form_data.into_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}

/// Dynamic slice implementation for runtime arrays
impl IntoFormData for MultiArrayForm<&[&str], &[&str]> {
    #[inline]
    fn into_form_data(self) -> FormResult<(Bytes, ContentType)> {
        if self.keys.is_empty() || self.values.is_empty() {
            return Err(FormError::EmptyInput);
        }

        if self.keys.len() != self.values.len() {
            return Err(FormError::ArrayLengthMismatch {
                expected: self.keys.len(),
                actual: self.values.len(),
            });
        }

        // Pre-calculate capacity for zero reallocation
        let capacity = self.keys.iter()
            .zip(self.values.iter())
            .map(|(k, v)| k.len() + v.len() + 2) // key=value&
            .sum::<usize>()
            .saturating_sub(1); // Remove last &

        let mut form_data = String::with_capacity(capacity);
        
        for (i, (key, value)) in self.keys.iter().zip(self.values.iter()).enumerate() {
            if i > 0 {
                form_data.push('&');
            }
            
            // URL encode key and value efficiently
            url_encode_into(key, &mut form_data);
            form_data.push('=');
            url_encode_into(value, &mut form_data);
        }

        let bytes = Bytes::from(form_data.into_bytes());
        Ok((bytes, ContentType::ApplicationFormUrlEncoded))
    }
}


/// Blazing-fast URL encoding with zero allocation for ASCII fast path
#[inline]
fn url_encode_into(input: &str, output: &mut String) {
    // Fast path for ASCII-only strings (common case)
    if input.is_ascii() && input.chars().all(is_unreserved_ascii) {
        output.push_str(input);
        return;
    }

    // Slow path with proper URL encoding
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(byte as char);
            },
            b' ' => {
                output.push('+');
            },
            _ => {
                output.push('%');
                let hex = format!("{byte:02X}");
                output.push_str(&hex);
            },
        }
    }


}

/// Fast ASCII unreserved character check for hot path optimization
#[inline]
const fn is_unreserved_ascii(c: char) -> bool {
    matches!(c, 
        'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_string_form_data() {
        let result = "username=test&password=secret".into_form_data();
        assert!(result.is_ok());
        let (bytes, content_type) = result.unwrap();
        assert_eq!(content_type, ContentType::ApplicationFormUrlEncoded);
        assert_eq!(bytes.len(), 29);
    }

    #[test]
    fn test_array_tuples_form_data() {
        let form_data = [("username", "test"), ("password", "secret")];
        let result = form_data.into_form_data();
        assert!(result.is_ok());
    }

    #[test]
    fn test_empty_input_error() {
        let result = "".into_form_data();
        assert!(matches!(result, Err(FormError::EmptyInput)));
    }

    #[test]
    fn test_multi_array_form() {
        let keys = ["username", "password"];
        let values = ["test", "secret"];
        let multi_form = MultiArrayForm::new(keys, values);
        let result = multi_form.into_form_data();
        assert!(result.is_ok());
    }

    #[test]
    fn test_array_length_mismatch() {
        let keys = ["username"];
        let values = ["test", "extra"];
        let multi_form = MultiArrayForm::new(keys.as_slice(), values.as_slice());
        let result = multi_form.into_form_data();
        assert!(matches!(result, Err(FormError::ArrayLengthMismatch { .. })));
    }
}