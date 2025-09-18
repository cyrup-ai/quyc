//! Intelligent header detection based on data types
//!
//! Provides functions for automatically detecting appropriate
//! Content-Type and Accept headers based on request body types and return types.

use super::core::ContentType;

/// Detect appropriate Content-Type based on data type
#[must_use] 
pub fn detect_content_type<T>() -> ContentType
where
    T: ?Sized + 'static,
{
    use std::any::TypeId;
    
    let type_id = TypeId::of::<T>();
    
    // Check for specific types
    if type_id == TypeId::of::<String>() || type_id == TypeId::of::<str>() {
        ContentType::TextPlain
    } else if type_id == TypeId::of::<Vec<u8>>() || type_id == TypeId::of::<[u8]>() {
        ContentType::ApplicationOctetStream
    } else if type_id == TypeId::of::<Vec<(String, String)>>() 
           || type_id == TypeId::of::<&[(String, String)]>()
           || type_id == TypeId::of::<Vec<(&str, &str)>>()
           || type_id == TypeId::of::<&[(&str, &str)]>() {
        ContentType::ApplicationFormUrlEncoded
    } else {
        // Default to JSON for complex types
        ContentType::ApplicationJson
    }
}

/// Detect appropriate Accept header based on return type
#[must_use] 
pub fn detect_accept_type<T>() -> ContentType
where
    T: ?Sized + 'static,
{
    use std::any::TypeId;
    
    let type_id = TypeId::of::<T>();
    
    // Check for specific types
    if type_id == TypeId::of::<String>() || type_id == TypeId::of::<str>() {
        ContentType::TextPlain
    } else if type_id == TypeId::of::<Vec<u8>>() || type_id == TypeId::of::<[u8]>() {
        ContentType::ApplicationOctetStream
    } else {
        // Default to JSON for complex types
        ContentType::ApplicationJson
    }
}