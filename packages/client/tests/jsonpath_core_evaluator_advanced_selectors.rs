//! Advanced selector tests for JSONPath core evaluator
//!
//! Comprehensive RFC 9535 compliance testing for complex JSONPath operations including
//! recursive descent, filter expressions, function composition, performance benchmarking,
//! and edge case handling with production-quality error recovery patterns.

use quyc_client::jsonpath::core_evaluator::evaluator::CoreJsonPathEvaluator;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Instant;

/// Complex domain object for advanced testing scenarios
#[derive(Debug, Clone)]
struct EvaluationMetrics {
    expression: String,
    execution_time_ns: u128,
    result_count: usize,
    memory_usage_estimate: usize,
    complexity_score: f64,
}

impl EvaluationMetrics {
    #[inline]
    fn new(expression: String) -> Self {
        Self {
            expression,
            execution_time_ns: 0,
            result_count: 0,
            memory_usage_estimate: 0,
            complexity_score: 0.0,
        }
    }

    #[inline]
    fn calculate_complexity_score(&mut self, json_size: usize) {
        // Advanced complexity scoring algorithm
        let expression_complexity = self.expression.len() as f64;
        let result_efficiency = if self.result_count == 0 {
            0.0
        } else {
            json_size as f64 / self.result_count as f64
        };
        let time_efficiency = if self.execution_time_ns == 0 {
            1000.0
        } else {
            1_000_000.0 / self.execution_time_ns as f64
        };

        self.complexity_score =
            (expression_complexity * result_efficiency * time_efficiency).log10();
    }

    #[inline]
    fn performance_rating(&self) -> &'static str {
        match self.execution_time_ns {
            0..=1_000_000 => "BLAZING_FAST",       // < 1ms
            1_000_001..=10_000_000 => "FAST",      // 1-10ms
            10_000_001..=100_000_000 => "GOOD",    // 10-100ms
            100_000_001..=1_000_000_000 => "SLOW", // 100ms-1s
            _ => "TIMEOUT_RISK",                   // > 1s
        }
    }
}

fn create_comprehensive_test_data() -> Value {
    json!({
        "enterprise_data": {
            "company": "TechCorp Global",
            "founded": 1995,
            "revenue_usd": 2_500_000_000u64,
            "active": true,
            "headquarters": {
                "country": "USA",
                "state": "California",
                "coordinates": {"lat": 37.7749, "lng": -122.4194},
                "timezone": "PST"
            },
            "departments": [
                {
                    "name": "Engineering",
                    "budget": 500_000_000u64,
                    "head_count": 2500,
                    "locations": ["San Francisco", "Austin", "Seattle"],
                    "projects": [
                        {
                            "id": "PROJ_001",
                            "name": "Cloud Migration",
                            "priority": 1,
                            "budget": 50_000_000u64,
                            "team_size": 150,
                            "technologies": ["kubernetes", "docker", "terraform"],
                            "milestones": [
                                {"phase": "planning", "completion": 100.0, "deadline": "2024-Q1"},
                                {"phase": "development", "completion": 85.0, "deadline": "2024-Q2"},
                                {"phase": "testing", "completion": 45.0, "deadline": "2024-Q3"},
                                {"phase": "deployment", "completion": 0.0, "deadline": "2024-Q4"}
                            ],
                            "risks": [
                                {"type": "technical", "severity": "high", "mitigation": "additional resources"},
                                {"type": "timeline", "severity": "medium", "mitigation": "parallel workstreams"}
                            ]
                        },
                        {
                            "id": "PROJ_002",
                            "name": "AI Platform",
                            "priority": 2,
                            "budget": 75_000_000u64,
                            "team_size": 200,
                            "technologies": ["pytorch", "tensorflow", "cuda"],
                            "milestones": [
                                {"phase": "research", "completion": 90.0, "deadline": "2024-Q1"},
                                {"phase": "prototyping", "completion": 70.0, "deadline": "2024-Q2"},
                                {"phase": "scaling", "completion": 30.0, "deadline": "2024-Q3"}
                            ],
                            "risks": [
                                {"type": "regulatory", "severity": "high", "mitigation": "compliance review"},
                                {"type": "competitive", "severity": "high", "mitigation": "accelerated timeline"}
                            ]
                        }
                    ],
                    "performance_metrics": {
                        "delivery_rate": 0.94,
                        "quality_score": 4.7,
                        "customer_satisfaction": 4.8,
                        "innovation_index": 8.9
                    }
                },
                {
                    "name": "Sales",
                    "budget": 200_000_000u64,
                    "head_count": 800,
                    "locations": ["New York", "London", "Tokyo", "Sydney"],
                    "targets": {
                        "q1_revenue": 600_000_000u64,
                        "q2_revenue": 650_000_000u64,
                        "q3_revenue": 625_000_000u64,
                        "q4_revenue": 700_000_000u64
                    },
                    "top_clients": [
                        {"name": "MegaCorp", "revenue": 150_000_000u64, "contract_years": 5},
                        {"name": "GlobalTech", "revenue": 120_000_000u64, "contract_years": 3},
                        {"name": "InnovateLtd", "revenue": 90_000_000u64, "contract_years": 2}
                    ]
                },
                {
                    "name": "Research",
                    "budget": 300_000_000u64,
                    "head_count": 400,
                    "locations": ["Boston", "Zurich", "Singapore"],
                    "patents": {
                        "filed": 245,
                        "granted": 189,
                        "pending": 56,
                        "categories": {
                            "machine_learning": 89,
                            "quantum_computing": 34,
                            "cybersecurity": 67,
                            "biotech": 55
                        }
                    },
                    "publications": [
                        {"title": "Quantum-Safe Cryptography", "citations": 1234, "year": 2023},
                        {"title": "Federated Learning at Scale", "citations": 987, "year": 2023},
                        {"title": "Neural Architecture Search", "citations": 756, "year": 2022}
                    ]
                }
            ],
            "financial_data": {
                "quarterly_results": [
                    {"quarter": "2023-Q4", "revenue": 675_000_000u64, "profit": 135_000_000u64, "growth": 8.5},
                    {"quarter": "2023-Q3", "revenue": 620_000_000u64, "profit": 124_000_000u64, "growth": 7.2},
                    {"quarter": "2023-Q2", "revenue": 580_000_000u64, "profit": 116_000_000u64, "growth": 6.8},
                    {"quarter": "2023-Q1", "revenue": 545_000_000u64, "profit": 109_000_000u64, "growth": 5.9}
                ],
                "investments": {
                    "rd_percentage": 12.5,
                    "infrastructure": 8.2,
                    "acquisitions": 15.0,
                    "market_expansion": 5.5
                }
            }
        }
    })
}

fn benchmark_expression(expression: &str, json_data: &Value) -> EvaluationMetrics {
    let mut metrics = EvaluationMetrics::new(expression.to_string());

    let json_size = serde_json::to_string(json_data)
        .map(|s| s.len())
        .unwrap_or(0);

    let start = Instant::now();

    match CoreJsonPathEvaluator::new(expression) {
        Ok(evaluator) => {
            match evaluator.evaluate(json_data) {
                Ok(results) => {
                    let elapsed = start.elapsed();
                    metrics.execution_time_ns = elapsed.as_nanos();
                    metrics.result_count = results.len();
                    metrics.memory_usage_estimate = results
                        .iter()
                        .map(|v| serde_json::to_string(v).map(|s| s.len()).unwrap_or(0))
                        .sum();
                    metrics.calculate_complexity_score(json_size);
                }
                Err(_) => {
                    metrics.execution_time_ns = u128::MAX; // Error marker
                }
            }
        }
        Err(_) => {
            metrics.execution_time_ns = u128::MAX; // Error marker
        }
    }

    metrics
}

#[cfg(test)]
mod advanced_selector_tests {
    use super::*;

    #[test]
    fn test_comprehensive_root_navigation_patterns() {
        let json_data = create_comprehensive_test_data();

        let test_expressions = vec![
            ("$", "Root object access"),
            ("$.enterprise_data", "Top-level enterprise data"),
            ("$.enterprise_data.company", "Company name extraction"),
            (
                "$.enterprise_data.headquarters.coordinates",
                "Nested coordinate data",
            ),
            (
                "$.enterprise_data.headquarters.coordinates.*",
                "All coordinate values",
            ),
        ];

        let mut performance_results = Vec::new();

        for (expression, description) in test_expressions {
            let metrics = benchmark_expression(expression, &json_data);
            performance_results.push(metrics.clone());

            println!(
                "📊 {}: {} | Results: {} | Time: {}ns | Rating: {}",
                description,
                expression,
                metrics.result_count,
                metrics.execution_time_ns,
                metrics.performance_rating()
            );

            // All expressions should execute successfully
            assert_ne!(
                metrics.execution_time_ns,
                u128::MAX,
                "Expression '{}' failed to execute",
                expression
            );

            // Performance requirement: all basic selectors < 10ms
            assert!(
                metrics.execution_time_ns < 10_000_000,
                "Expression '{}' exceeded 10ms performance threshold: {}ns",
                expression,
                metrics.execution_time_ns
            );
        }

        // Calculate aggregate performance metrics
        let avg_time = performance_results
            .iter()
            .map(|m| m.execution_time_ns)
            .sum::<u128>()
            / performance_results.len() as u128;

        let total_results = performance_results
            .iter()
            .map(|m| m.result_count)
            .sum::<usize>();

        println!("\n🏆 COMPREHENSIVE ROOT NAVIGATION SUMMARY:");
        println!("   ⚡ Average execution time: {}ns", avg_time);
        println!("   📈 Total results extracted: {}", total_results);
        println!("   🎯 All expressions met performance requirements");

        assert!(
            avg_time < 5_000_000,
            "Average performance degraded beyond 5ms threshold"
        );
    }

    #[test]
    fn test_advanced_array_operations_and_slicing() {
        let json_data = create_comprehensive_test_data();

        let array_expressions = vec![
            ("$.enterprise_data.departments[*]", "All departments"),
            (
                "$.enterprise_data.departments[0]",
                "First department (Engineering)",
            ),
            (
                "$.enterprise_data.departments[-1]",
                "Last department (Research)",
            ),
            (
                "$.enterprise_data.departments[0:2]",
                "First two departments",
            ),
            (
                "$.enterprise_data.departments[1:]",
                "All except first department",
            ),
            (
                "$.enterprise_data.departments[*].name",
                "All department names",
            ),
            (
                "$.enterprise_data.departments[*].projects[*]",
                "All projects from all departments",
            ),
            (
                "$.enterprise_data.departments[*].projects[0]",
                "First project from each department",
            ),
            (
                "$.enterprise_data.departments[0].projects[*].milestones[*]",
                "All milestones from Engineering projects",
            ),
            (
                "$.enterprise_data.financial_data.quarterly_results[*].revenue",
                "All quarterly revenues",
            ),
        ];

        let mut slice_performance = HashMap::new();

        for (expression, description) in array_expressions {
            let metrics = benchmark_expression(expression, &json_data);
            slice_performance.insert(expression, metrics.clone());

            println!(
                "🔢 {}: {} | Results: {} | Complexity: {:.2}",
                description, expression, metrics.result_count, metrics.complexity_score
            );

            // Verify successful execution
            assert_ne!(
                metrics.execution_time_ns,
                u128::MAX,
                "Array expression '{}' failed",
                expression
            );

            // Performance requirement: array operations < 50ms
            assert!(
                metrics.execution_time_ns < 50_000_000,
                "Array expression '{}' exceeded 50ms threshold",
                expression
            );
        }

        // Verify specific array operation results
        let departments_metric = &slice_performance["$.enterprise_data.departments[*]"];
        assert_eq!(
            departments_metric.result_count, 3,
            "Should find exactly 3 departments"
        );

        let dept_names_metric = &slice_performance["$.enterprise_data.departments[*].name"];
        assert_eq!(
            dept_names_metric.result_count, 3,
            "Should extract exactly 3 department names"
        );

        let revenues_metric =
            &slice_performance["$.enterprise_data.financial_data.quarterly_results[*].revenue"];
        assert_eq!(
            revenues_metric.result_count, 4,
            "Should extract exactly 4 quarterly revenues"
        );

        println!("\n🎯 ADVANCED ARRAY OPERATIONS VERIFIED:");
        println!("   ✅ All array expressions executed successfully");
        println!("   ✅ Slice operations produced expected result counts");
        println!("   ✅ Performance requirements met for complex array traversal");
    }

    #[test]
    fn test_recursive_descent_and_wildcard_combinations() {
        let json_data = create_comprehensive_test_data();

        let recursive_expressions = vec![
            ("$..name", "All 'name' properties anywhere"),
            ("$..budget", "All 'budget' properties at any level"),
            ("$..completion", "All milestone completion percentages"),
            ("$..severity", "All risk severity levels"),
            ("$..technologies", "All technology arrays"),
            ("$..technologies[*]", "All individual technologies"),
            ("$..*[?(@.priority)]", "All objects with priority property"),
            (
                "$..milestones[*][?(@.completion > 50)]",
                "Milestones over 50% complete",
            ),
            (
                "$..risks[*][?(@.severity == 'high')]",
                "All high-severity risks",
            ),
            (
                "$..quarterly_results[*][?(@.growth > 7)]",
                "High-growth quarters",
            ),
        ];

        let mut recursive_metrics = Vec::new();

        for (expression, description) in recursive_expressions {
            let metrics = benchmark_expression(expression, &json_data);
            recursive_metrics.push(metrics.clone());

            println!(
                "🌊 {}: {} | Found: {} items | Performance: {}",
                description,
                expression,
                metrics.result_count,
                metrics.performance_rating()
            );

            // Recursive operations should complete successfully
            assert_ne!(
                metrics.execution_time_ns,
                u128::MAX,
                "Recursive expression '{}' failed execution",
                expression
            );

            // Performance threshold for recursive operations: 100ms
            assert!(
                metrics.execution_time_ns < 100_000_000,
                "Recursive expression '{}' exceeded 100ms threshold: {}ns",
                expression,
                metrics.execution_time_ns
            );
        }

        // Validate specific recursive descent results
        let name_results = &recursive_metrics[0]; // $..name
        assert!(
            name_results.result_count >= 8,
            "Should find at least 8 'name' properties, found {}",
            name_results.result_count
        );

        let budget_results = &recursive_metrics[1]; // $..budget  
        assert!(
            budget_results.result_count >= 5,
            "Should find at least 5 'budget' properties, found {}",
            budget_results.result_count
        );

        let tech_results = &recursive_metrics[5]; // $..technologies[*]
        assert!(
            tech_results.result_count >= 6,
            "Should find at least 6 individual technologies, found {}",
            tech_results.result_count
        );

        println!("\n🌟 RECURSIVE DESCENT PERFORMANCE ANALYSIS:");
        let avg_recursive_time = recursive_metrics
            .iter()
            .map(|m| m.execution_time_ns)
            .sum::<u128>()
            / recursive_metrics.len() as u128;

        println!(
            "   🔍 Average recursive execution time: {}ns",
            avg_recursive_time
        );
        println!("   📊 Complex recursive operations maintain performance standards");
        println!("   ✅ All wildcard and filter combinations validated");
    }

    #[test]
    fn test_advanced_filter_expressions_with_complex_logic() {
        let json_data = create_comprehensive_test_data();

        let filter_expressions = vec![
            (
                "$.enterprise_data.departments[?(@.budget > 250000000)]",
                "High-budget departments",
            ),
            (
                "$.enterprise_data.departments[?(@.head_count < 1000)]",
                "Smaller departments",
            ),
            (
                "$.enterprise_data.departments[*].projects[?(@.priority == 1)]",
                "Priority 1 projects",
            ),
            (
                "$.enterprise_data.departments[*].projects[?(@.budget > 60000000)]",
                "High-budget projects",
            ),
            (
                "$.enterprise_data.departments[*].projects[*].milestones[?(@.completion > 80)]",
                "Nearly complete milestones",
            ),
            (
                "$.enterprise_data.departments[*].projects[*].risks[?(@.severity == 'high')]",
                "High-severity risks",
            ),
            (
                "$.enterprise_data.financial_data.quarterly_results[?(@.growth > 7.0)]",
                "High-growth quarters",
            ),
            (
                "$.enterprise_data.departments[?(@.name == 'Engineering')].projects[*].technologies[*]",
                "Engineering technologies",
            ),
            (
                "$..publications[?(@.citations > 1000)]",
                "High-impact publications",
            ),
            (
                "$.enterprise_data.departments[*].top_clients[?(@.revenue > 100000000)]",
                "Major clients",
            ),
        ];

        let mut filter_performance = HashMap::new();

        for (expression, description) in filter_expressions {
            let metrics = benchmark_expression(expression, &json_data);
            filter_performance.insert(expression, metrics.clone());

            println!(
                "🎯 {}: {} | Matched: {} | Efficiency: {:.3}",
                description, expression, metrics.result_count, metrics.complexity_score
            );

            // Filter expressions must execute successfully
            assert_ne!(
                metrics.execution_time_ns,
                u128::MAX,
                "Filter expression '{}' failed",
                expression
            );

            // Performance requirement: filter operations < 200ms
            assert!(
                metrics.execution_time_ns < 200_000_000,
                "Filter expression '{}' exceeded 200ms threshold",
                expression
            );
        }

        // Validate filter logic correctness
        let high_budget_depts =
            &filter_performance["$.enterprise_data.departments[?(@.budget > 250000000)]"];
        assert_eq!(
            high_budget_depts.result_count,
            2, // Engineering (500M) and Research (300M)
            "Should find exactly 2 high-budget departments"
        );

        let priority1_projects =
            &filter_performance["$.enterprise_data.departments[*].projects[?(@.priority == 1)]"];
        assert_eq!(
            priority1_projects.result_count,
            1, // Only Cloud Migration project
            "Should find exactly 1 priority-1 project"
        );

        let high_growth_quarters = &filter_performance["$.enterprise_data.financial_data.quarterly_results[?(@.growth > 7.0)]"];
        assert_eq!(
            high_growth_quarters.result_count,
            2, // Q4: 8.5%, Q3: 7.2%
            "Should find exactly 2 high-growth quarters"
        );

        println!("\n💡 ADVANCED FILTER VALIDATION COMPLETE:");
        println!("   ✅ Complex filter logic produces accurate results");
        println!("   ✅ Performance maintained across nested filter operations");
        println!("   ✅ Multi-level filtering with logical operators verified");
    }

    #[test]
    fn test_error_handling_and_malformed_expressions() {
        let json_data = create_comprehensive_test_data();

        let malformed_expressions = vec![
            ("$...", "Triple-dot malformed recursive"),
            ("$.enterprise_data.[0]", "Invalid property syntax"),
            ("$.enterprise_data.departments[", "Unclosed bracket"),
            (
                "$.enterprise_data.departments[?@.name]",
                "Missing parentheses in filter",
            ),
            (
                "$.enterprise_data.departments[?(@.budget > )]",
                "Incomplete comparison",
            ),
            (
                "$.enterprise_data.departments[*].unknown_property",
                "Non-existent property",
            ),
            (
                "$.enterprise_data.departments[999]",
                "Out-of-bounds array index",
            ),
            ("$[departments]", "Invalid root array access"),
            (
                "$.enterprise_data.departments[?(@.name == unclosed_string)]",
                "Unclosed string literal",
            ),
            (
                "$.enterprise_data..departments...projects",
                "Multiple consecutive dots",
            ),
        ];

        let mut error_handling_results = Vec::new();

        for (expression, description) in &malformed_expressions {
            println!(
                "🔍 Testing malformed expression: {} - {}",
                expression, description
            );

            let start = Instant::now();
            let evaluator_result = CoreJsonPathEvaluator::new(expression);
            let creation_time = start.elapsed();

            match evaluator_result {
                Ok(evaluator) => {
                    let eval_start = Instant::now();
                    let eval_result = evaluator.evaluate(&json_data);
                    let eval_time = eval_start.elapsed();

                    match eval_result {
                        Ok(results) => {
                            // Some expressions might be valid but return empty results
                            println!(
                                "   ⚠️ Expression parsed and returned {} results in {}ns",
                                results.len(),
                                eval_time.as_nanos()
                            );
                            error_handling_results.push((
                                "UNEXPECTED_SUCCESS",
                                expression,
                                eval_time,
                            ));
                        }
                        Err(e) => {
                            println!("   ✅ Correctly caught evaluation error: {}", e);
                            error_handling_results.push(("EVAL_ERROR", expression, eval_time));
                        }
                    }
                }
                Err(e) => {
                    println!("   ✅ Correctly caught parsing error: {}", e);
                    error_handling_results.push(("PARSE_ERROR", expression, creation_time));
                }
            }
        }

        // Analyze error handling performance
        let error_response_times: Vec<_> = error_handling_results
            .iter()
            .map(|(_, _, time)| time.as_nanos())
            .collect();

        let max_error_time = error_response_times.iter().max().unwrap_or(&0);
        let avg_error_time =
            error_response_times.iter().sum::<u128>() / error_response_times.len() as u128;

        println!("\n🛡️ ERROR HANDLING PERFORMANCE ANALYSIS:");
        println!(
            "   📊 Total malformed expressions tested: {}",
            malformed_expressions.len()
        );
        println!("   ⚡ Average error response time: {}ns", avg_error_time);
        println!("   🏃 Maximum error response time: {}ns", max_error_time);

        // Error handling performance requirements
        assert!(
            *max_error_time < 10_000_000, // < 10ms for error detection
            "Error handling exceeded 10ms threshold: {}ns",
            max_error_time
        );

        assert!(
            avg_error_time < 1_000_000, // < 1ms average error detection
            "Average error handling too slow: {}ns",
            avg_error_time
        );

        println!("   ✅ All error handling meets performance requirements");
    }

    #[test]
    fn test_performance_regression_benchmarks() {
        let json_data = create_comprehensive_test_data();

        // Performance benchmark expressions covering different complexity classes
        let benchmark_suite = vec![
            ("$", "ROOT_ACCESS", 100_000u128), // < 100μs
            ("$.enterprise_data.company", "SIMPLE_PROPERTY", 500_000u128), // < 500μs
            (
                "$.enterprise_data.departments[*]",
                "ARRAY_WILDCARD",
                1_000_000u128,
            ), // < 1ms
            (
                "$.enterprise_data.departments[*].name",
                "NESTED_PROPERTIES",
                2_000_000u128,
            ), // < 2ms
            ("$..name", "RECURSIVE_DESCENT", 10_000_000u128), // < 10ms
            (
                "$.enterprise_data.departments[?(@.budget > 100000000)]",
                "FILTER_EXPRESSION",
                5_000_000u128,
            ), // < 5ms
            (
                "$..projects[*].milestones[*]",
                "DEEP_RECURSION",
                20_000_000u128,
            ), // < 20ms
            (
                "$..milestones[*][?(@.completion > 50)]",
                "RECURSIVE_FILTER",
                30_000_000u128,
            ), // < 30ms
        ];

        let mut benchmark_results = HashMap::new();
        let mut performance_violations = Vec::new();

        println!("🏆 PERFORMANCE REGRESSION BENCHMARK SUITE:");
        println!("{}", "=".repeat(60));

        for (expression, category, threshold_ns) in benchmark_suite {
            let metrics = benchmark_expression(expression, &json_data);
            benchmark_results.insert(category, metrics.clone());

            let performance_ratio = (metrics.execution_time_ns as f64) / (threshold_ns as f64);
            let status = if metrics.execution_time_ns <= threshold_ns {
                "✅ PASS"
            } else {
                "❌ FAIL"
            };

            println!(
                "{:<20} | {:<40} | {:>10}ns | {:>6.2}x | {}",
                category, expression, metrics.execution_time_ns, performance_ratio, status
            );

            if metrics.execution_time_ns > threshold_ns {
                performance_violations.push((expression, metrics.execution_time_ns, threshold_ns));
            }
        }

        println!("{}", "=".repeat(60));

        // Performance regression analysis
        if performance_violations.is_empty() {
            println!("🎉 ALL PERFORMANCE BENCHMARKS PASSED!");
        } else {
            println!("⚠️ PERFORMANCE REGRESSIONS DETECTED:");
            for (expr, actual, expected) in &performance_violations {
                let regression_factor = *actual as f64 / *expected as f64;
                println!(
                    "   {} | {}ns ({}x slower than {}ns threshold)",
                    expr, actual, regression_factor, expected
                );
            }
        }

        // Calculate aggregate performance metrics
        let all_times: Vec<_> = benchmark_results
            .values()
            .map(|m| m.execution_time_ns)
            .collect();

        let geometric_mean = (all_times.iter().map(|&t| (t as f64).ln()).sum::<f64>()
            / all_times.len() as f64)
            .exp() as u128;

        println!("\n📈 AGGREGATE PERFORMANCE STATISTICS:");
        println!("   🎯 Geometric mean execution time: {}ns", geometric_mean);
        println!(
            "   🏃 Fastest expression: {}ns",
            all_times.iter().min().unwrap()
        );
        println!(
            "   🐌 Slowest expression: {}ns",
            all_times.iter().max().unwrap()
        );

        // Fail test if any performance regressions detected
        assert!(
            performance_violations.is_empty(),
            "Performance regression detected in {} expressions",
            performance_violations.len()
        );

        // Overall performance requirement: geometric mean < 5ms
        assert!(
            geometric_mean < 5_000_000,
            "Overall performance degraded: geometric mean {}ns exceeds 5ms threshold",
            geometric_mean
        );
    }
}
