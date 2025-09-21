//! Request and response types for requestbin server with complete MessageChunk implementations

use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use ystream::prelude::MessageChunk;
use quyc::BadChunk;


#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SerdeRequestType {
    pub message: String,
    pub data: Vec<String>,
}

// Manual implementation for JSON serialization support


#[derive(Deserialize, Serialize, Debug, Default)]
pub struct SerdeResponseType {
    pub result: String,
    pub count: u32,
}

impl From<BadChunk> for SerdeResponseType {
    fn from(_bad_chunk: BadChunk) -> Self {
        SerdeResponseType {
            result: "error".to_string(),
            count: 0,
        }
    }
}

impl MessageChunk for SerdeResponseType {
    fn bad_chunk(_error: String) -> Self {
        Self {
            result: "error".to_string(),
            count: 0,
        }
    }
    
    fn error(&self) -> Option<&str> {
        if self.result == "error" {
            Some(&self.result)
        } else {
            None
        }
    }
}

// JSON request/response types
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct JsonRequest {
    pub user_id: u64,
    pub username: String,
    pub permissions: Vec<String>,
    pub metadata: HashMap<String, String>,
}

// Manual implementation for JSON serialization support


#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct JsonResponse {
    pub success: bool,
    pub user_id: u64,
    pub created_at: String,
    pub roles: Vec<String>,
    pub settings: HashMap<String, i32>,
}

impl From<BadChunk> for JsonResponse {
    fn from(_bad_chunk: BadChunk) -> Self {
        JsonResponse {
            success: false,
            user_id: 0,
            created_at: String::new(),
            roles: Vec::new(),
            settings: HashMap::new(),
        }
    }
}

impl MessageChunk for JsonResponse {
    fn bad_chunk(_error: String) -> Self {
        Self {
            success: false,
            user_id: 0,
            created_at: String::new(),
            roles: Vec::new(),
            settings: HashMap::new(),
        }
    }
    
    fn error(&self) -> Option<&str> {
        if !self.success {
            Some("Request failed")
        } else {
            None
        }
    }
}

// Form request/response types
#[derive(Serialize, Deserialize, Debug, Clone)]
#[allow(dead_code)]
pub struct FormRequest {
    pub product_id: String,
    pub quantity: i32,
    pub price: f64,
    pub category: String,
}

// Manual implementation for JSON serialization support


#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct FormResponse {
    pub order_id: String,
    pub total_cost: f64,
    pub estimated_delivery: String,
    pub items: Vec<String>,
    pub discount_applied: bool,
}

impl From<BadChunk> for FormResponse {
    fn from(_bad_chunk: BadChunk) -> Self {
        FormResponse {
            order_id: String::new(),
            total_cost: 0.0,
            estimated_delivery: String::new(),
            items: Vec::new(),
            discount_applied: false,
        }
    }
}

impl MessageChunk for FormResponse {
    fn bad_chunk(_error: String) -> Self {
        Self {
            order_id: String::new(),
            total_cost: 0.0,
            estimated_delivery: String::new(),
            items: Vec::new(),
            discount_applied: false,
        }
    }
    
    fn error(&self) -> Option<&str> {
        if self.order_id.is_empty() {
            Some("Order processing failed")
        } else {
            None
        }
    }
}

// Binary/Text request/response types
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BinaryRequest {
    pub file_name: String,
    pub file_size: u64,
    pub checksum: String,
    pub mime_type: String,
}

// Manual implementation for JSON serialization support


#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct BinaryResponse {
    pub upload_id: String,
    pub status: String,
    pub bytes_processed: u64,
    pub validation_result: bool,
}

impl From<BadChunk> for BinaryResponse {
    fn from(_bad_chunk: BadChunk) -> Self {
        BinaryResponse {
            upload_id: String::new(),
            status: "error".to_string(),
            bytes_processed: 0,
            validation_result: false,
        }
    }
}

impl MessageChunk for BinaryResponse {
    fn bad_chunk(_error: String) -> Self {
        Self {
            upload_id: String::new(),
            status: "error".to_string(),
            bytes_processed: 0,
            validation_result: false,
        }
    }
    
    fn error(&self) -> Option<&str> {
        if self.status == "error" {
            Some(&self.status)
        } else {
            None
        }
    }
}