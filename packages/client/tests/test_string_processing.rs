//! String processing tests
//!
//! Tests string handling in HTTP requests and responses, including JSON processing,
//! URL encoding, and header value processing.

use quyc_client::http::request::HttpRequest;
use std::collections::HashMap;

#[test]
fn test_json_string_processing() {
    // Test that JSON strings with various characters are handled correctly
    let mut test_data = HashMap::new();
    test_data.insert("simple".to_string(), "hello world".to_string());
    test_data.insert("with_quotes".to_string(), "He said \"hello\"".to_string());
    test_data.insert(
        "with_escapes".to_string(),
        "Line 1\nLine 2\tTabbed".to_string(),
    );
    test_data.insert("with_unicode".to_string(), "Hello 世界 🌍".to_string());
    test_data.insert("empty".to_string(), "".to_string());

    // Create request with JSON body
    let request = HttpRequest::post("https://httpbin.org/post").json(&test_data);

    // Verify the request was created successfully
    assert!(request.body().is_some(), "Request should have a body");

    if let Some(body) = request.body() {
        match body {
            quyc_client::http::request::RequestBody::Json(json_value) => {
                let obj = json_value.as_object().expect("Should be JSON object");
                assert_eq!(obj.len(), 5, "Should have all 5 test fields");

                // Verify specific values were preserved
                assert_eq!(obj["simple"].as_str().unwrap(), "hello world");
                assert_eq!(obj["with_quotes"].as_str().unwrap(), "He said \"hello\"");
                assert_eq!(
                    obj["with_escapes"].as_str().unwrap(),
                    "Line 1\nLine 2\tTabbed"
                );
                assert_eq!(obj["with_unicode"].as_str().unwrap(), "Hello 世界 🌍");
                assert_eq!(obj["empty"].as_str().unwrap(), "");
            }
            _ => panic!("Expected JSON body"),
        }
    }

    println!("✅ JSON string processing test passed");
}

#[test]
fn test_text_body_processing() {
    // Test various text content types
    let test_cases = [
        "Simple text",
        "Text with\nnewlines\nand\ttabs",
        "Text with \"quotes\" and 'apostrophes'",
        "Unicode text: 你好世界 🚀",
        "Special chars: !@#$%^&*()_+-={}[]|\\:;\"'<>?,./",
        "", // Empty string
    ];

    for (i, text) in test_cases.iter().enumerate() {
        let request = HttpRequest::post("https://httpbin.org/post").body_text(*text);

        assert!(request.body().is_some(), "Request {} should have a body", i);

        if let Some(body) = request.body() {
            match body {
                quyc_client::http::request::RequestBody::Text(body_text) => {
                    assert_eq!(body_text, text, "Text body {} should match input", i);
                }
                _ => panic!("Expected text body for test case {}", i),
            }
        }
    }

    println!("✅ Text body processing test passed");
}

#[test]
fn test_header_string_processing() {
    // Test header values with various string content
    let request = HttpRequest::get("https://example.com")
        .header("X-Simple", "simple-value")
        .header("X-With-Spaces", "value with spaces")
        .header("X-With-Numbers", "value123")
        .header("X-With-Special", "value-with_special.chars")
        .header("X-Empty", "");

    let headers = request.headers();

    assert_eq!(headers.get("X-Simple").unwrap(), "simple-value");
    assert_eq!(headers.get("X-With-Spaces").unwrap(), "value with spaces");
    assert_eq!(headers.get("X-With-Numbers").unwrap(), "value123");
    assert_eq!(
        headers.get("X-With-Special").unwrap(),
        "value-with_special.chars"
    );
    assert_eq!(headers.get("X-Empty").unwrap(), "");

    println!("✅ Header string processing test passed");
}

#[test]
fn test_url_string_processing() {
    // Test URL construction with various string components
    // Note: URL parsing may normalize URLs (e.g., add trailing slashes)
    let test_cases = vec![
        ("https://example.com", "https://example.com/"), // Normalized
        ("https://example.com/", "https://example.com/"),
        ("https://example.com/path", "https://example.com/path"),
        ("https://example.com/path/", "https://example.com/path/"),
    ];

    for (input_url, expected_url) in test_cases {
        let request = HttpRequest::get(input_url);
        assert_eq!(
            request.url().as_str(),
            expected_url,
            "URL should be normalized correctly"
        );
    }

    println!("✅ URL string processing test passed");
}

#[test]
fn test_query_parameter_string_processing() {
    // Test query parameters with various string values
    let params = vec![
        ("simple", "value"),
        ("with_spaces", "hello world"),
        ("with_special", "value!@#$%"),
        ("empty", ""),
        ("unicode", "测试"),
    ];

    let request = HttpRequest::get("https://example.com").query(&params);

    let url_str = request.url().as_str();

    // Verify the URL contains query parameters
    assert!(url_str.contains("?"), "URL should contain query parameters");
    assert!(
        url_str.contains("simple=value"),
        "Should contain simple parameter"
    );
    assert!(url_str.contains("empty="), "Should contain empty parameter");

    println!("✅ Query parameter string processing test passed");
}

#[test]
fn test_form_data_string_processing() {
    // Test form data with various string values
    let mut form_data = HashMap::new();
    form_data.insert("field1".to_string(), "value1".to_string());
    form_data.insert("field2".to_string(), "value with spaces".to_string());
    form_data.insert("field3".to_string(), "".to_string());
    form_data.insert("unicode_field".to_string(), "Unicode: 🌟".to_string());

    let request = HttpRequest::post("https://httpbin.org/post").form(form_data.clone());

    assert!(request.body().is_some(), "Form request should have a body");

    if let Some(body) = request.body() {
        match body {
            quyc_client::http::request::RequestBody::Form(form) => {
                assert_eq!(form.len(), 4, "Should have all 4 form fields");
                assert_eq!(form["field1"], "value1");
                assert_eq!(form["field2"], "value with spaces");
                assert_eq!(form["field3"], "");
                assert_eq!(form["unicode_field"], "Unicode: 🌟");
            }
            _ => panic!("Expected form body"),
        }
    }

    println!("✅ Form data string processing test passed");
}
