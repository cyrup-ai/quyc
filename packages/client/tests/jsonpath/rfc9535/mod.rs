//! RFC 9535 JSONPath Standard Compliance Tests
//!
//! This module contains comprehensive tests for RFC 9535 compliance,
//! ensuring the JSONPath implementation meets all standard requirements.

// Core compliance tests
#[path = "../../jsonpath_rfc9535_abnf_compliance.rs"]
pub mod abnf_compliance;
#[path = "../../jsonpath_rfc9535_abnf_grammar_tests.rs"]
pub mod abnf_grammar_tests;
#[path = "../../jsonpath_rfc9535_core_requirements_tests.rs"]
pub mod core_requirements_tests;
#[path = "../../jsonpath_rfc9535_core_syntax.rs"]
pub mod core_syntax;
#[path = "../../jsonpath_rfc9535_iana_compliance.rs"]
pub mod iana_compliance;
#[path = "../../jsonpath_rfc9535_iregexp_compliance.rs"]
pub mod iregexp_compliance;

// Feature tests
#[path = "../../jsonpath_rfc9535_advanced_features_tests.rs"]
pub mod advanced_features_tests;
#[path = "../../jsonpath_rfc9535_array_slice_algorithms.rs"]
pub mod array_slice_algorithms;
#[path = "../../jsonpath_rfc9535_array_slice_selectors.rs"]
pub mod array_slice_selectors;
#[path = "../../jsonpath_rfc9535_bracket_escape_sequences.rs"]
pub mod bracket_escape_sequences;
#[path = "../../jsonpath_rfc9535_current_node_identifier_tests.rs"]
pub mod current_node_identifier_tests;
#[path = "../../jsonpath_rfc9535_filter_precedence.rs"]
pub mod filter_precedence;
#[path = "../../jsonpath_rfc9535_filter_precedence_comprehensive_tests.rs"]
pub mod filter_precedence_comprehensive_tests;
#[path = "../../jsonpath_rfc9535_filter_selectors.rs"]
pub mod filter_selectors;
#[path = "../../jsonpath_rfc9535_segment_traversal.rs"]
pub mod segment_traversal;
#[path = "../../jsonpath_rfc9535_segments.rs"]
pub mod segments;
#[path = "../../jsonpath_rfc9535_selectors.rs"]
pub mod selectors;
#[path = "../../jsonpath_rfc9535_shorthand_syntax_validation.rs"]
pub mod shorthand_syntax_validation;
#[path = "../../jsonpath_rfc9535_singular_queries.rs"]
pub mod singular_queries;

// Function system tests
#[path = "../../jsonpath_rfc9535_function_composition_tests.rs"]
pub mod function_composition_tests;
#[path = "../../jsonpath_rfc9535_function_count.rs"]
pub mod function_count;
#[path = "../../jsonpath_rfc9535_function_extensions.rs"]
pub mod function_extensions;
#[path = "../../jsonpath_rfc9535_function_length.rs"]
pub mod function_length;
#[path = "../../jsonpath_rfc9535_function_system_tests.rs"]
pub mod function_system_tests;
#[path = "../../jsonpath_rfc9535_function_type_system.rs"]
pub mod function_type_system;
#[path = "../../jsonpath_rfc9535_function_well_typedness.rs"]
pub mod function_well_typedness;

// Comparison and compatibility tests
#[path = "../../jsonpath_rfc9535_comparison_edge_cases.rs"]
pub mod comparison_edge_cases;
#[path = "../../jsonpath_rfc9535_json_pointer_compatibility_tests.rs"]
pub mod json_pointer_compatibility_tests;
#[path = "../../jsonpath_rfc9535_xpath_equivalence.rs"]
pub mod xpath_equivalence;

// Error handling and security
#[path = "../../jsonpath_rfc9535_dos_protection_tests.rs"]
pub mod dos_protection_tests;
#[path = "../../jsonpath_rfc9535_error_handling.rs"]
pub mod error_handling;
#[path = "../../jsonpath_rfc9535_security_compliance.rs"]
pub mod security_compliance;
#[path = "../../jsonpath_rfc9535_security_error_tests.rs"]
pub mod security_error_tests;

// Data types and semantics
#[path = "../../jsonpath_rfc9535_null_semantics.rs"]
pub mod null_semantics;
#[path = "../../jsonpath_rfc9535_string_literals.rs"]
pub mod string_literals;
#[path = "../../jsonpath_rfc9535_unicode_compliance.rs"]
pub mod unicode_compliance;

// Path normalization and validation
#[path = "../../jsonpath_rfc9535_normalized_paths.rs"]
pub mod normalized_paths;
#[path = "../../jsonpath_rfc9535_wellformedness_validity_comprehensive.rs"]
pub mod wellformedness_validity_comprehensive;

// Performance and streaming
#[path = "../../jsonpath_rfc9535_performance_compliance.rs"]
pub mod performance_compliance;
#[path = "../../jsonpath_rfc9535_streaming_behavior.rs"]
pub mod streaming_behavior;

// Integration and boundary tests
#[path = "../../jsonpath_rfc9535_ijson_boundary_tests.rs"]
pub mod ijson_boundary_tests;
#[path = "../../jsonpath_rfc9535_integration.rs"]
pub mod integration;

// Examples and documentation
#[path = "../../jsonpath_rfc9535_examples.rs"]
pub mod examples;
#[path = "../../jsonpath_rfc9535_official_examples.rs"]
pub mod official_examples;
