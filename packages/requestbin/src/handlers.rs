//! Request handlers for the requestbin test server
//!
//! Contains all HTTP method handlers that demonstrate various request/response patterns

use axum::{
    body::Body,
    extract::{Form, Json},
    http::{HeaderMap, StatusCode},
    response::{Json as ResponseJson, Response},
};
use std::collections::HashMap;
use tokio_stream::StreamExt;

use crate::types::{SerdeResponseType, SerdeRequestType, JsonRequest, JsonResponse, FormResponse, BinaryRequest, BinaryResponse};

// Handler for basic GET request - returns plain text
pub async fn handle_get_hello() -> &'static str {
    "hi there"
}

// Handler for GET request that returns JSON SerdeResponseType
pub async fn handle_get_json() -> ResponseJson<SerdeResponseType> {
    let response = SerdeResponseType {
        result: "JSON response from GET".to_string(),
        count: 42,
    };
    ResponseJson(response)
}

// Handler for test server that logs received payload and headers
pub async fn handle_post(
    headers: HeaderMap,
    Json(payload): Json<SerdeRequestType>,
) -> ResponseJson<SerdeResponseType> {
    println!("🚀 Server received payload: {payload:#?}");
    println!("📋 Server received headers:");
    for (name, value) in &headers {
        if let Ok(value_str) = value.to_str() {
            println!("   {name}: {value_str}");
        } else {
            println!("   {name}: <binary_data>");
        }
    }
    println!();

    let response = SerdeResponseType {
        result: format!("Processed: {}", payload.message),
        count: u32::try_from(payload.data.len()).unwrap_or(0),
    };

    println!("📤 Server responding with: {response:#?}");
    ResponseJson(response)
}

// Handler for CSV download
///
/// # Panics
/// Panics if HTTP response building fails at the lowest level, which should never happen in practice.
pub async fn handle_csv_download() -> Response<String> {
    let csv_data = "name,age,city\nJohn,30,NYC\nJane,25,LA\nBob,35,Chicago";

    Response::builder()
        .header("content-type", "text/csv")
        .header("content-disposition", "attachment; filename=\"test.csv\"")
        .header("content-length", csv_data.len().to_string())
        .body(csv_data.to_string())
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body("Error building response".to_string())
                .unwrap_or_else(|_| {
                    // This should never fail - basic response building
                    panic!(
                        "Critical HTTP response building failure: unable to create error response"
                    )
                })
        })
}

// HEAD handler for CSV download - same headers as GET but no body
pub async fn handle_csv_download_head() -> Response<String> {
    let csv_data = "name,age,city\nJohn,30,NYC\nJane,25,LA\nBob,35,Chicago";

    Response::builder()
        .header("content-type", "text/csv")
        .header("content-disposition", "attachment; filename=\"test.csv\"")
        .header("content-length", csv_data.len().to_string())
        .body(String::new()) // Empty body for HEAD request
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(String::new())
                .unwrap_or_else(|_| {
                    // This should never fail - basic response building
                    panic!(
                        "Critical HTTP response building failure: unable to create error response"
                    )
                })
        })
}

// Handler for large file download to demonstrate progress monitoring
pub async fn handle_large_file_download() -> Response<Body> {
    // Generate 2MB of data in chunks to show real progress
    let total_size = 2 * 1024 * 1024; // 2MB
    let chunk_size = 64 * 1024; // 64KB chunks
    let chunks_count = total_size / chunk_size;

    // Create streaming body with artificial delays
    let stream = tokio_stream::iter(0..chunks_count)
        .throttle(std::time::Duration::from_millis(100)) // 100ms delay per chunk
        .map(move |_| {
            // Generate random-ish data for each chunk
            let chunk = vec![0x42u8; chunk_size]; // Fill with 'B' bytes
            Ok::<bytes::Bytes, axum::Error>(chunk.into())
        });

    Response::builder()
        .header("content-type", "application/octet-stream")
        .header("content-length", total_size.to_string())
        .header(
            "content-disposition",
            "attachment; filename=\"large-file.bin\"",
        )
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::empty())
                .unwrap_or_else(|_| {
                    // This should never fail - basic response building
                    panic!(
                        "Critical HTTP response building failure: unable to create error response"
                    )
                })
        })
}

// HEAD handler for large file download - same headers as GET but no body
pub async fn handle_large_file_download_head() -> Response<Body> {
    let total_size = 2 * 1024 * 1024; // 2MB

    Response::builder()
        .header("content-type", "application/octet-stream")
        .header("content-length", total_size.to_string())
        .header(
            "content-disposition",
            "attachment; filename=\"large-file.bin\"",
        )
        .body(Body::empty()) // Empty body for HEAD request
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::empty())
                .unwrap_or_else(|_| {
                    // This should never fail - basic response building
                    panic!(
                        "Critical HTTP response building failure: unable to create error response"
                    )
                })
        })
}

// PUT handler for JSON content - JsonRequest -> JsonResponse
///
/// # Errors
/// Returns `StatusCode` if processing fails, though this implementation never fails.
pub async fn handle_put_json(
    headers: HeaderMap,
    Json(payload): Json<JsonRequest>,
) -> Result<ResponseJson<JsonResponse>, StatusCode> {
    println!("🔄 PUT JSON received: {payload:#?}");
    println!("📋 Headers: {:?}", headers.get("content-type"));

    // Transform JsonRequest -> JsonResponse to prove different serialization/deserialization
    let mut settings = std::collections::HashMap::new();
    settings.insert("notifications".to_string(), 1);
    settings.insert("theme".to_string(), 2);
    settings.insert("language".to_string(), 3);

    let response = JsonResponse {
        success: true,
        user_id: payload.user_id + 1000,
        created_at: chrono::Utc::now().to_rfc3339(),
        roles: payload
            .permissions
            .into_iter()
            .map(|p| format!("role_{p}"))
            .collect(),
        settings,
    };

    println!("📤 PUT JSON responding: {response:#?}");
    Ok(ResponseJson(response))
}

// PUT handler for form-urlencoded content - FormRequest -> FormResponse
///
/// # Errors
/// Returns `StatusCode` if processing fails, though this implementation never fails.
pub async fn handle_put_form(
    headers: HeaderMap,
    Form(params): Form<HashMap<String, String>>,
) -> Result<ResponseJson<FormResponse>, StatusCode> {
    println!("🔄 PUT Form received: {params:#?}");
    println!("📋 Headers: {:?}", headers.get("content-type"));

    // Parse form params into FormRequest-like data, respond with FormResponse
    let product_id = params
        .get("product_id")
        .map_or("unknown", |s| s.as_str())
        .to_string();
    let quantity: i32 = params
        .get("quantity")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let price: f64 = params
        .get("price")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);

    let response = FormResponse {
        order_id: format!("ORD-{product_id}-{}", chrono::Utc::now().timestamp()),
        total_cost: price * f64::from(quantity),
        estimated_delivery: "2025-01-30".to_string(),
        items: vec![format!("{product_id} x{quantity}")],
        discount_applied: quantity > 5,
    };

    println!("📤 PUT Form responding: {response:#?}");
    Ok(ResponseJson(response))
}

// PUT handler for binary/text content - BinaryRequest -> BinaryResponse
///
/// # Errors
/// Returns `StatusCode` if processing fails, though this implementation never fails.
pub async fn handle_put_binary(
    headers: HeaderMap,
    Json(payload): Json<BinaryRequest>,
) -> Result<ResponseJson<BinaryResponse>, StatusCode> {
    println!("🔄 PUT Binary received: {payload:#?}");
    println!("📋 Headers: {:?}", headers.get("content-type"));

    // Transform BinaryRequest -> BinaryResponse
    let response = BinaryResponse {
        upload_id: format!("UPLOAD-{}", chrono::Utc::now().timestamp()),
        status: "processed".to_string(),
        bytes_processed: payload.file_size,
        validation_result: payload.checksum.len() > 10,
    };

    println!("📤 PUT Binary responding: {response:#?}");
    Ok(ResponseJson(response))
}

// PUT handler for raw body content (any content type) - used by body.rs example
pub async fn handle_put_body(
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ResponseJson<JsonResponse> {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown");

    println!("🔄 PUT Body received: {} bytes", body.len());
    println!("📋 Content-Type: {content_type}");
    println!("📋 Headers ({} total):", headers.len());
    for (name, value) in &headers {
        if let Ok(value_str) = value.to_str() {
            println!("   {name}: {value_str}");
        } else {
            println!("   {name}: <binary_data>");
        }
    }

    // Show body preview (first 100 bytes)
    let preview = if body.len() > 100 {
        format!(
            "{}... ({} more bytes)",
            String::from_utf8_lossy(&body[..100]),
            body.len() - 100
        )
    } else {
        String::from_utf8_lossy(&body).to_string()
    };
    println!("📤 Body preview: {preview}");
    println!();

    // Return a generic success response
    let mut settings = std::collections::HashMap::new();
    settings.insert(
        "content_type".to_string(),
        i32::from(content_type.contains("text")),
    );
    settings.insert("body_size".to_string(), i32::try_from(body.len()).unwrap_or(i32::MAX));

    let response = JsonResponse {
        success: true,
        user_id: 12345,
        created_at: chrono::Utc::now().to_rfc3339(),
        roles: vec!["body_handler".to_string()],
        settings,
    };

    println!("📤 PUT Body responding: {response:#?}");
    ResponseJson(response)
}

// DELETE handler for resource deletion - returns SerdeResponseType
pub async fn handle_delete(headers: HeaderMap) -> ResponseJson<SerdeResponseType> {
    println!("🗑️ DELETE request received");
    println!("📋 Headers ({} total):", headers.len());
    for (name, value) in &headers {
        if let Ok(value_str) = value.to_str() {
            println!("   {name}: {value_str}");
        } else {
            println!("   {name}: <binary_data>");
        }
    }
    println!();

    // Extract resource info from headers if present
    let resource_id = headers
        .get("x-resource-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown");

    let resource_type = headers
        .get("x-resource-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("resource");

    // Simulate successful deletion
    let response = SerdeResponseType {
        result: format!("deleted_{resource_type}_{resource_id}"),
        count: 1,
    };

    println!("📤 DELETE responding: {response:#?}");
    ResponseJson(response)
}
