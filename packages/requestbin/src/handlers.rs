//! HTTP request handlers for the requestbin server

use std::collections::HashMap;
use axum::{
    body::Body,
    extract::{Form, Json},
    http::{HeaderMap, StatusCode},
    response::{Json as ResponseJson, Response},
};
use crate::types::*;

/// Basic GET handler that returns a simple string
pub async fn handle_get_hello() -> &'static str {
    "hi there"
}

/// POST handler that processes JSON requests and logs details
pub async fn handle_post(
    headers: HeaderMap,
    Json(payload): Json<SerdeRequestType>,
) -> ResponseJson<Vec<SerdeResponseType>> {
    println!("🚀 Server received payload: {:#?}", payload);
    println!("📋 Server received headers:");
    for (name, value) in headers.iter() {
        if let Ok(value_str) = value.to_str() {
            println!("   {}: {}", name, value_str);
        } else {
            println!("   {}: <binary_data>", name);
        }
    }
    println!();

    let response = SerdeResponseType {
        result: format!("Processed: {}", payload.message),
        count: payload.data.len() as u32,
    };

    println!("📤 Server responding with: {:#?}", response);
    ResponseJson(vec![response])
}

/// CSV download handler for file download testing
pub async fn handle_csv_download() -> Response<String> {
    let csv_data = "name,age,city\nJohn,30,NYC\nJane,25,LA\nBob,35,Chicago";

    Response::builder()
        .header("content-type", "text/csv")
        .header("content-disposition", "attachment; filename=\"test.csv\"")
        .body(csv_data.to_string())
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body("Error building response".to_string())
                .unwrap()
        })
}