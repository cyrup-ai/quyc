//! Request and response types for testing HTTP client functionality

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Basic JSON request type for testing
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SerdeRequestType {
    pub message: String,
    pub data: Vec<String>,
}

/// Basic JSON response type for testing
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
pub struct SerdeResponseType {
    pub result: String,
    pub count: u32,
}

/// Complex JSON request for advanced testing
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct JsonRequest {
    pub user_id: u64,
    pub username: String,
    pub permissions: Vec<String>,
    pub metadata: HashMap<String, String>,
}

/// Complex JSON response for advanced testing
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct JsonResponse {
    pub success: bool,
    pub user_id: u64,
    pub created_at: String,
    pub roles: Vec<String>,
    pub settings: HashMap<String, i32>,
}

/// Form request type for form-urlencoded testing
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FormRequest {
    pub product_id: String,
    pub quantity: i32,
    pub price: f64,
    pub category: String,
}

/// Form response type for form-urlencoded testing
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct FormResponse {
    pub order_id: String,
    pub total_cost: f64,
    pub estimated_delivery: String,
    pub items: Vec<String>,
    pub discount_applied: bool,
}

/// Binary request type for binary data testing
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BinaryRequest {
    pub file_name: String,
    pub file_size: u64,
    pub checksum: String,
    pub mime_type: String,
}

/// Binary response type for binary data testing
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct BinaryResponse {
    pub upload_id: String,
    pub status: String,
    pub bytes_processed: u64,
    pub validation_result: bool,
}