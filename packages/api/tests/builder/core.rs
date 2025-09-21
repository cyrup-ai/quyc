//! Builder module tests
//!
//! Tests for HTTP3 builder functionality, mirroring src/builder.rs

use quyc::{Auth, Quyc};
use requestbin::SerdeResponseType;

#[cfg(test)]
mod builder_tests {
    use super::*;

    #[tokio::test]
    async fn debug_test() {
        env_logger::try_init().ok(); // Ignore error if already initialized

        println!("🔍 Starting debug test...");

        let response: SerdeResponseType =
            Quyc::debug().get("https://httpbin.org/get").collect_one();

        println!("🔍 Response: {:?}", response);
    }

    #[tokio::test]
    async fn test_fluent_builder_get_request() {
        // This test uses httpbin.org, a public testing service.
        let url = "https://httpbin.org/get";

        let response: SerdeResponseType = Quyc::debug().get(url).collect_one();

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
}
