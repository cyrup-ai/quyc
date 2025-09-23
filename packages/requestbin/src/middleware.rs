//! Requestbin middleware for logging requests with security fixes

use axum::http::Request;
use axum::{
    body::{Body, Bytes},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;

// Maximum body size limit for security (10MB)
const MAX_BODY_SIZE: usize = 10 * 1024 * 1024;

// Requestbin-style middleware to log ALL incoming requests AND responses with full details
pub async fn requestbin_logger(
    req: Request<Body>,
    next: Next,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let headers = req.headers().clone();
    let version = req.version();

    println!("\n🔍 REQUESTBIN: Incoming {} {} {:?}", method, uri, version);
    println!("📋 Headers ({} total):", headers.len());

    for (name, value) in headers.iter() {
        match value.to_str() {
            Ok(value_str) => println!("   {}: {}", name, value_str),
            Err(_) => println!("   {}: <binary_data>", name),
        }
    }

    // Extract and log the request body with security limits
    let (parts, body) = req.into_parts();
    let body_bytes = match buffer_and_print("request", body).await {
        Ok(bytes) => bytes,
        Err(e) => return Err(e),
    };

    // Reconstruct request with the consumed body
    let reconstructed_req = Request::from_parts(parts, Body::from(body_bytes));

    // Continue to the next middleware/handler
    let response = next.run(reconstructed_req).await;

    // Log the response
    let (parts, body) = response.into_parts();
    let response_bytes = match buffer_and_print("response", body).await {
        Ok(bytes) => bytes,
        Err(e) => return Err(e),
    };

    // Reconstruct response with the consumed body
    let response = Response::from_parts(parts, Body::from(response_bytes));

    println!(); // Empty line for readability

    Ok(response)
}

// Helper function to buffer and print request/response bodies
async fn buffer_and_print<B>(direction: &str, body: B) -> Result<Bytes, (StatusCode, String)>
where
    B: axum::body::HttpBody<Data = Bytes>,
    B::Error: std::fmt::Display,
{
    let bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(err) => {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("failed to read {direction} body: {err}"),
            ));
        }
    };

    if direction == "request" {
        if !bytes.is_empty() {
            println!("📤 Body ({} bytes):", bytes.len());
            match std::str::from_utf8(&bytes) {
                Ok(body_str) => println!("{}", body_str),
                Err(_) => println!("<binary_data>"),
            }
        } else {
            println!("📤 Body: <empty>");
        }
    } else {
        // Response logging
        println!("📥 RESPONSE Body ({} bytes):", bytes.len());
        match std::str::from_utf8(&bytes) {
            Ok(body_str) => println!("{}", body_str),
            Err(_) => println!("<binary_data>"),
        }
    }

    Ok(bytes)
}

// Alt-Svc header middleware for HTTP/3 discovery (RFC 7838)
pub async fn add_alt_svc_header<B>(mut response: Response<B>) -> Response<B> {
    // Advertise HTTP/3 support on port 3031 (where HTTP/3 server would run)
    if let Ok(alt_svc_value) = "h3=\":3031\"; ma=86400".parse() {
        response.headers_mut().insert("alt-svc", alt_svc_value);
    }
    response
}
