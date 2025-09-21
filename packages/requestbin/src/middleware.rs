//! Requestbin middleware for logging requests with security fixes

use axum::http::Request;
use axum::{
    body::Body,
    middleware::Next,
    response::Response,
    http::StatusCode,
};

// Maximum body size limit for security (10MB)
const MAX_BODY_SIZE: usize = 10 * 1024 * 1024;

// Requestbin-style middleware to log ALL incoming requests with full details
pub async fn requestbin_logger(
    req: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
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

    // Extract and log the body with security limits
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, MAX_BODY_SIZE).await {
        Ok(bytes) => bytes,
        Err(e) => {
            println!("❌ Error reading body (size limit {}MB): {}", MAX_BODY_SIZE / 1024 / 1024, e);
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
    };

    if !body_bytes.is_empty() {
        println!("📤 Body ({} bytes):", body_bytes.len());
        match std::str::from_utf8(&body_bytes) {
            Ok(body_str) => println!("{}", body_str),
            Err(_) => println!("<binary_data>"),
        }
    } else {
        println!("📤 Body: <empty>");
    }

    println!(); // Empty line for readability

    // Reconstruct request with the consumed body
    let reconstructed_req = Request::from_parts(parts, Body::from(body_bytes));

    // Continue to the next middleware/handler
    let response = next.run(reconstructed_req).await;

    Ok(response)
}

// Alt-Svc header middleware for HTTP/3 discovery (RFC 7838)
pub async fn add_alt_svc_header<B>(mut response: Response<B>) -> Response<B> {
    // Advertise HTTP/3 support on port 3031 (where HTTP/3 server would run)
    if let Ok(alt_svc_value) = "h3=\":3031\"; ma=86400".parse() {
        response.headers_mut().insert("alt-svc", alt_svc_value);
    }
    response
}