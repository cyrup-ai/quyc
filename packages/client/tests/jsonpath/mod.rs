//! JSONPath module tests
//!
//! Tests mirroring the source module structure in src/json_path/

#[path = "../jsonpath_ast.rs"]
pub mod ast;
#[path = "../jsonpath_buffer.rs"]
pub mod buffer;
#[path = "../jsonpath_compiler.rs"]
pub mod compiler;
pub mod deserializer;
#[path = "../jsonpath_error.rs"]
pub mod error;
#[path = "../jsonpath_expression.rs"]
pub mod expression;
#[path = "../jsonpath_filter.rs"]
pub mod filter;
#[path = "../jsonpath_filter_parser.rs"]
pub mod filter_parser;
#[path = "../jsonpath_functions.rs"]
pub mod functions;
#[path = "../jsonpath_parser.rs"]
pub mod parser;
#[path = "../jsonpath_selector_parser.rs"]
pub mod selector_parser;
#[path = "../jsonpath_state_machine.rs"]
pub mod state_machine;
#[path = "../jsonpath_tokenizer.rs"]
pub mod tokens;
#[path = "../jsonpath_tokens.rs"]
pub mod tokenizer;

// Moved from root level
#[path = "../jsonpath_buffer_tests.rs"]
pub mod buffer_tests;
#[path = "../jsonpath_deserializer_tests.rs"]
pub mod deserializer_tests;
#[path = "../jsonpath_error_tests.rs"]
pub mod error_tests;
#[path = "../jsonpath_parser_tests.rs"]
pub mod parser_tests;
#[path = "../jsonpath_state_machine_tests.rs"]
pub mod state_machine_tests;
#[path = "../jsonpath_streaming_tests.rs"]
pub mod streaming_tests;

// RFC 9535 Compliance Tests
pub mod rfc9535;
