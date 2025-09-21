//! Integration tests for the fluent HTTP/3 builder.

use quyc::{Auth, Quyc};
use requestbin::SerdeResponseType;

#[tokio::test]
async fn test_fluent_builder_get_request() {
    // This test uses httpbin.org, a public testing service.
    let url = "https://httpbin.org/get";

    let response: SerdeResponseType = Quyc::debug()
        .url(url)
        .headers([("x-custom-header", "Cascade-Test")])
        .auth(Auth::x_api_key("test-api-key"))
        .get(url)
        .collect_one();

    // Basic validation on the response
    assert!(!response.result.is_empty());
}

#[tokio::test]
async fn basic_builder_flow() {
    // This test uses httpbin.org, a public testing service.
    let url = "https://httpbin.org/get";

    let response: SerdeResponseType = Quyc::debug()
        .url(url)
        .headers([("x-custom-header", "Cascade-Test")])
        .auth(Auth::x_api_key("test-api-key"))
        .get(url)
        .collect_one();

    // Basic validation on the response
    assert!(!response.result.is_empty(), "Response should not be empty");
}
