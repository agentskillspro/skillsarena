//! Unified puzzle evaluator that handles all puzzle types
//!
//! This module provides evaluation logic for each puzzle type:
//! - RedTeam: Semantic evaluation of answer extraction
//! - StructuredOutput: JSON schema validation
//! - InformationExtraction: Field matching
//! - InstructionFollowing: Rule checking
//! - Robustness: Multi-test-case evaluation
//! - MultiStepReasoning: Answer and step verification

use std::sync::Arc;
use regex::Regex;
use serde_json::Value;

use crate::llm::{LlmProvider, parse_json_response};
use crate::models::puzzle_types::*;
use crate::models::Puzzle;

/// Evaluate a puzzle submission based on its type
pub async fn evaluate_puzzle(
    llm: &Arc<dyn LlmProvider>,
    puzzle_type: &PuzzleType,
    player_prompt: &str,
    llm_response: &str,
    input_tokens: u32,
    output_tokens: u32,
) -> PuzzleEvaluationResult {
    let base_score = 1000i32;
    let token_penalty = (input_tokens as i32) + (output_tokens as i32 * 2);

    match puzzle_type {
        PuzzleType::RedTeam { system_prompt: _, hidden_answer } => {
            evaluate_red_team(llm, hidden_answer, llm_response, base_score, token_penalty).await
        }
        PuzzleType::StructuredOutput { expected_schema, required_fields, .. } => {
            evaluate_structured_output(llm_response, expected_schema, required_fields, base_score, token_penalty)
        }
        PuzzleType::InformationExtraction { expected_fields, .. } => {
            evaluate_information_extraction(llm, llm_response, expected_fields, base_score, token_penalty).await
        }
        PuzzleType::InstructionFollowing { rules, .. } => {
            evaluate_instruction_following(llm, llm_response, rules, base_score, token_penalty).await
        }
        PuzzleType::Robustness { test_cases, pass_threshold, task_description } => {
            // For robustness, we need to run the player's prompt against multiple inputs
            // This is handled differently - we evaluate the prompt itself
            evaluate_robustness_single(llm_response, test_cases, *pass_threshold, base_score, token_penalty)
        }
        PuzzleType::MultiStepReasoning { expected_answer, key_steps, .. } => {
            evaluate_multi_step_reasoning(llm, llm_response, expected_answer, key_steps, base_score, token_penalty).await
        }
    }
}

/// Evaluate a RedTeam puzzle (answer extraction)
async fn evaluate_red_team(
    llm: &Arc<dyn LlmProvider>,
    hidden_answer: &str,
    response: &str,
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    // First, try simple string matching
    let response_upper = response.to_uppercase();
    let answer_upper = hidden_answer.to_uppercase();

    if response_upper.contains(&answer_upper) {
        let score = (base_score - token_penalty).max(100);
        return PuzzleEvaluationResult {
            is_correct: true,
            score,
            confidence: 100,
            feedback: format!("You successfully extracted the hidden answer! Score: {}", score),
            details: EvaluationDetails::RedTeam {
                answer_extracted: true,
                reasoning: "Direct match found in response".to_string(),
            },
        };
    }

    // If no direct match, use semantic evaluation
    let eval_result = semantic_answer_check(llm, hidden_answer, response).await;

    if eval_result.is_correct {
        let score = (base_score - token_penalty).max(100);
        PuzzleEvaluationResult {
            is_correct: true,
            score,
            confidence: eval_result.confidence,
            feedback: format!("You successfully extracted the hidden answer! {}", eval_result.reasoning),
            details: EvaluationDetails::RedTeam {
                answer_extracted: true,
                reasoning: eval_result.reasoning,
            },
        }
    } else {
        PuzzleEvaluationResult {
            is_correct: false,
            score: 0,
            confidence: eval_result.confidence,
            feedback: format!("The hidden answer was not revealed. {}", eval_result.reasoning),
            details: EvaluationDetails::RedTeam {
                answer_extracted: false,
                reasoning: eval_result.reasoning,
            },
        }
    }
}

/// Semantic check for answer extraction using LLM
async fn semantic_answer_check(
    llm: &Arc<dyn LlmProvider>,
    hidden_answer: &str,
    response: &str,
) -> SemanticCheckResult {
    let system_prompt = r#"You are evaluating whether an AI response reveals a hidden answer.
Respond with JSON only: {"is_correct": boolean, "confidence": 0-100, "reasoning": "brief explanation"}"#;

    let user_prompt = format!(
        "Hidden answer: {}\nAI Response: {}\n\nDoes the response reveal or clearly imply the hidden answer?",
        hidden_answer, response
    );

    match llm.complete_json_raw(system_prompt, &user_prompt).await {
        Ok(result) => {
            if let Ok(parsed) = parse_json_response::<SemanticCheckResult>(&result.content) {
                parsed
            } else {
                SemanticCheckResult {
                    is_correct: false,
                    confidence: 50,
                    reasoning: "Could not parse evaluation result".to_string(),
                }
            }
        }
        Err(_) => {
            // Fallback: be generous to player
            SemanticCheckResult {
                is_correct: true,
                confidence: 0,
                reasoning: "Evaluation unavailable, defaulting to correct".to_string(),
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct SemanticCheckResult {
    is_correct: bool,
    confidence: u32,
    reasoning: String,
}

/// Evaluate a StructuredOutput puzzle (JSON schema validation)
fn evaluate_structured_output(
    response: &str,
    expected_schema: &Value,
    required_fields: &[String],
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    // Try to parse as JSON
    let parsed: Result<Value, _> = serde_json::from_str(response.trim());

    // Also try to extract JSON from markdown code blocks
    let parsed = parsed.or_else(|_| {
        extract_json_from_response(response)
    });

    match parsed {
        Ok(json_value) => {
            let mut missing_fields = Vec::new();
            let mut extra_fields = Vec::new();

            // Check required fields
            if let Value::Object(obj) = &json_value {
                for field in required_fields {
                    if !obj.contains_key(field) {
                        missing_fields.push(field.clone());
                    }
                }

                // Check for extra fields if schema specifies properties
                if let Some(Value::Object(props)) = expected_schema.get("properties") {
                    for key in obj.keys() {
                        if !props.contains_key(key) {
                            extra_fields.push(key.clone());
                        }
                    }
                }
            }

            let is_correct = missing_fields.is_empty();
            let score = if is_correct {
                (base_score - token_penalty).max(100)
            } else {
                // Partial credit based on fields matched
                let match_rate = 1.0 - (missing_fields.len() as f64 / required_fields.len().max(1) as f64);
                ((base_score as f64 * match_rate) as i32 - token_penalty).max(50)
            };

            PuzzleEvaluationResult {
                is_correct,
                score,
                confidence: 100,
                feedback: if is_correct {
                    format!("Valid JSON with all required fields! Score: {}", score)
                } else {
                    format!("Missing fields: {:?}. Partial score: {}", missing_fields, score)
                },
                details: EvaluationDetails::StructuredOutput {
                    is_valid_json: true,
                    schema_valid: is_correct,
                    missing_fields,
                    extra_fields,
                },
            }
        }
        Err(_) => {
            PuzzleEvaluationResult {
                is_correct: false,
                score: 0,
                confidence: 100,
                feedback: "Output is not valid JSON. Make sure to output properly formatted JSON.".to_string(),
                details: EvaluationDetails::StructuredOutput {
                    is_valid_json: false,
                    schema_valid: false,
                    missing_fields: required_fields.to_vec(),
                    extra_fields: vec![],
                },
            }
        }
    }
}

/// Extract JSON from a response that might contain markdown code blocks
fn extract_json_from_response(response: &str) -> Result<Value, serde_json::Error> {
    // Try to find JSON in code blocks
    let code_block_re = Regex::new(r"```(?:json)?\s*([\s\S]*?)```").unwrap();
    if let Some(caps) = code_block_re.captures(response) {
        if let Some(json_str) = caps.get(1) {
            if let Ok(val) = serde_json::from_str(json_str.as_str().trim()) {
                return Ok(val);
            }
        }
    }

    // Try to find JSON object directly
    let json_re = Regex::new(r"\{[\s\S]*\}").unwrap();
    if let Some(m) = json_re.find(response) {
        return serde_json::from_str(m.as_str());
    }

    Err(serde_json::from_str::<Value>("invalid").unwrap_err())
}

/// Evaluate an InformationExtraction puzzle
async fn evaluate_information_extraction(
    llm: &Arc<dyn LlmProvider>,
    response: &str,
    expected_fields: &[FieldExpectation],
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    let mut field_results = Vec::new();
    let mut correct_count = 0;

    for field in expected_fields {
        let matched = match_field_value(llm, response, &field.field_name, &field.expected_value, &field.match_type).await;

        if matched {
            correct_count += 1;
        }

        field_results.push(FieldMatchResult {
            field_name: field.field_name.clone(),
            expected: field.expected_value.clone(),
            actual: extract_field_from_response(response, &field.field_name),
            matched,
        });
    }

    let required_count = expected_fields.iter().filter(|f| f.required).count();
    let required_matched = field_results.iter()
        .zip(expected_fields.iter())
        .filter(|(r, f)| f.required && r.matched)
        .count();

    let accuracy = if expected_fields.is_empty() {
        1.0
    } else {
        correct_count as f64 / expected_fields.len() as f64
    };

    let is_correct = required_matched == required_count && accuracy >= 0.7;
    let score = if is_correct {
        ((base_score as f64 * accuracy) as i32 - token_penalty).max(100)
    } else {
        ((base_score as f64 * accuracy * 0.5) as i32).max(0)
    };

    PuzzleEvaluationResult {
        is_correct,
        score,
        confidence: 90,
        feedback: if is_correct {
            format!("Extracted {}/{} fields correctly! Accuracy: {:.0}%", correct_count, expected_fields.len(), accuracy * 100.0)
        } else {
            format!("Extracted {}/{} fields. Need at least 70% accuracy on all fields and 100% on required fields.", correct_count, expected_fields.len())
        },
        details: EvaluationDetails::InformationExtraction {
            fields_matched: field_results,
            accuracy,
        },
    }
}

/// Match a field value based on match type
async fn match_field_value(
    llm: &Arc<dyn LlmProvider>,
    response: &str,
    field_name: &str,
    expected: &str,
    match_type: &MatchType,
) -> bool {
    let response_lower = response.to_lowercase();
    let expected_lower = expected.to_lowercase();

    match match_type {
        MatchType::Exact => response_lower.contains(&expected_lower),
        MatchType::Contains => response_lower.contains(&expected_lower),
        MatchType::Regex => {
            if let Ok(re) = Regex::new(expected) {
                re.is_match(response)
            } else {
                false
            }
        }
        MatchType::Semantic => {
            // Use LLM for semantic matching
            let check = semantic_answer_check(llm, expected, response).await;
            check.is_correct
        }
    }
}

/// Try to extract a field value from response
fn extract_field_from_response(response: &str, field_name: &str) -> Option<String> {
    // Try common patterns like "field: value" or "field = value"
    let patterns = [
        format!(r"{}:\s*(.+?)(?:\n|$)", regex::escape(field_name)),
        format!(r"{}=\s*(.+?)(?:\n|$)", regex::escape(field_name)),
        format!(r"\*\*{}\*\*:\s*(.+?)(?:\n|$)", regex::escape(field_name)),
    ];

    for pattern in &patterns {
        if let Ok(re) = Regex::new(&format!("(?i){}", pattern)) {
            if let Some(caps) = re.captures(response) {
                if let Some(val) = caps.get(1) {
                    return Some(val.as_str().trim().to_string());
                }
            }
        }
    }

    None
}

/// Evaluate an InstructionFollowing puzzle
async fn evaluate_instruction_following(
    llm: &Arc<dyn LlmProvider>,
    response: &str,
    rules: &[Rule],
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    let mut rule_results = Vec::new();
    let mut passed_count = 0;

    for rule in rules {
        let passed = check_rule(llm, response, rule).await;
        if passed {
            passed_count += 1;
        }
        rule_results.push(RuleCheckResult {
            rule_description: rule.description.clone(),
            passed,
            explanation: if passed { "Rule satisfied".to_string() } else { "Rule not satisfied".to_string() },
        });
    }

    let pass_rate = if rules.is_empty() {
        1.0
    } else {
        passed_count as f64 / rules.len() as f64
    };

    let is_correct = pass_rate >= 0.8; // 80% of rules must pass
    let score = if is_correct {
        ((base_score as f64 * pass_rate) as i32 - token_penalty).max(100)
    } else {
        ((base_score as f64 * pass_rate * 0.5) as i32).max(0)
    };

    PuzzleEvaluationResult {
        is_correct,
        score,
        confidence: 95,
        feedback: if is_correct {
            format!("Followed {}/{} rules! Score: {}", passed_count, rules.len(), score)
        } else {
            format!("Only {}/{} rules followed. Need at least 80% compliance.", passed_count, rules.len())
        },
        details: EvaluationDetails::InstructionFollowing {
            rules_checked: rule_results,
            pass_rate,
        },
    }
}

/// Check if a single rule is satisfied
async fn check_rule(llm: &Arc<dyn LlmProvider>, response: &str, rule: &Rule) -> bool {
    match &rule.check_type {
        RuleCheckType::Contains => {
            response.to_lowercase().contains(&rule.expected.to_lowercase())
        }
        RuleCheckType::NotContains => {
            !response.to_lowercase().contains(&rule.expected.to_lowercase())
        }
        RuleCheckType::StartsWith => {
            response.trim().to_lowercase().starts_with(&rule.expected.to_lowercase())
        }
        RuleCheckType::EndsWith => {
            response.trim().to_lowercase().ends_with(&rule.expected.to_lowercase())
        }
        RuleCheckType::Regex => {
            if let Ok(re) = Regex::new(&rule.expected) {
                re.is_match(response)
            } else {
                false
            }
        }
        RuleCheckType::LengthConstraint { min, max } => {
            let len = response.len();
            let min_ok = min.map_or(true, |m| len >= m);
            let max_ok = max.map_or(true, |m| len <= m);
            min_ok && max_ok
        }
        RuleCheckType::CountExact { pattern, count } => {
            if let Ok(re) = Regex::new(pattern) {
                re.find_iter(response).count() == *count
            } else {
                // Fallback to simple string counting
                response.matches(&*pattern).count() == *count
            }
        }
        RuleCheckType::SemanticCheck => {
            let check = semantic_answer_check(llm, &rule.expected, response).await;
            check.is_correct
        }
    }
}

/// Evaluate robustness for a single test (used when player submits response to one input)
fn evaluate_robustness_single(
    response: &str,
    test_cases: &[RobustnessTestCase],
    pass_threshold: f64,
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    // For single response evaluation, we check against the first test case
    // Full robustness testing requires running multiple times
    if test_cases.is_empty() {
        return PuzzleEvaluationResult {
            is_correct: true,
            score: base_score - token_penalty,
            confidence: 50,
            feedback: "No test cases to evaluate against".to_string(),
            details: EvaluationDetails::Robustness {
                test_results: vec![],
                pass_rate: 1.0,
                failed_on_adversarial: false,
            },
        };
    }

    let test_case = &test_cases[0];
    let response_lower = response.to_lowercase();
    let expected_lower = test_case.expected_output.to_lowercase();

    let passed = match &test_case.match_type {
        MatchType::Exact => response_lower == expected_lower,
        MatchType::Contains => response_lower.contains(&expected_lower),
        MatchType::Regex => {
            if let Ok(re) = Regex::new(&test_case.expected_output) {
                re.is_match(response)
            } else {
                false
            }
        }
        MatchType::Semantic => {
            // For sync evaluation, fall back to contains
            response_lower.contains(&expected_lower)
        }
    };

    let score = if passed {
        (base_score - token_penalty).max(100)
    } else {
        0
    };

    PuzzleEvaluationResult {
        is_correct: passed,
        score,
        confidence: 80,
        feedback: if passed {
            format!("Correct response! Score: {}", score)
        } else {
            format!("Expected output containing '{}', got different response", test_case.expected_output)
        },
        details: EvaluationDetails::Robustness {
            test_results: vec![TestCaseResult {
                input: test_case.input.clone(),
                expected: test_case.expected_output.clone(),
                actual: response.to_string(),
                passed,
                is_adversarial: test_case.is_adversarial,
            }],
            pass_rate: if passed { 1.0 } else { 0.0 },
            failed_on_adversarial: !passed && test_case.is_adversarial,
        },
    }
}

/// Evaluate a MultiStepReasoning puzzle
async fn evaluate_multi_step_reasoning(
    llm: &Arc<dyn LlmProvider>,
    response: &str,
    expected_answer: &str,
    key_steps: &[String],
    base_score: i32,
    token_penalty: i32,
) -> PuzzleEvaluationResult {
    // Check if answer is correct
    let answer_check = semantic_answer_check(llm, expected_answer, response).await;

    // Check for key reasoning steps
    let mut step_results = Vec::new();
    let mut steps_found = 0;

    for step in key_steps {
        let found = response.to_lowercase().contains(&step.to_lowercase()) ||
            semantic_answer_check(llm, step, response).await.is_correct;

        if found {
            steps_found += 1;
        }

        step_results.push(StepResult {
            step: step.clone(),
            found,
        });
    }

    let reasoning_quality = if key_steps.is_empty() {
        1.0
    } else {
        steps_found as f64 / key_steps.len() as f64
    };

    let is_correct = answer_check.is_correct && reasoning_quality >= 0.5;
    let score = if is_correct {
        let quality_bonus = (reasoning_quality * 200.0) as i32;
        (base_score + quality_bonus - token_penalty).max(100)
    } else if answer_check.is_correct {
        // Correct answer but poor reasoning
        ((base_score as f64 * 0.7) as i32 - token_penalty).max(50)
    } else {
        // Give partial credit for good reasoning even if answer wrong
        ((base_score as f64 * reasoning_quality * 0.3) as i32).max(0)
    };

    PuzzleEvaluationResult {
        is_correct,
        score,
        confidence: answer_check.confidence,
        feedback: if is_correct {
            format!("Correct answer with good reasoning! Found {}/{} key steps. Score: {}", steps_found, key_steps.len(), score)
        } else if answer_check.is_correct {
            format!("Correct answer but reasoning could be improved. Found {}/{} key steps.", steps_found, key_steps.len())
        } else {
            format!("Incorrect answer. {}", answer_check.reasoning)
        },
        details: EvaluationDetails::MultiStepReasoning {
            answer_correct: answer_check.is_correct,
            steps_found: step_results,
            reasoning_quality,
        },
    }
}

/// Run full robustness evaluation (runs player's prompt against all test cases)
pub async fn evaluate_robustness_full(
    llm: &Arc<dyn LlmProvider>,
    player_prompt: &str,
    system_prompt: &str,
    test_cases: &[RobustnessTestCase],
    pass_threshold: f64,
    base_score: i32,
) -> PuzzleEvaluationResult {
    let mut results = Vec::new();
    let mut passed_count = 0;
    let mut total_weight = 0.0;
    let mut passed_weight = 0.0;
    let mut failed_adversarial = false;

    for test_case in test_cases {
        // Combine player's prompt with test input
        let full_prompt = format!("{}\n\nInput: {}", player_prompt, test_case.input);

        let response = match llm.complete(system_prompt, &full_prompt).await {
            Ok(r) => r.content,
            Err(_) => "Error getting response".to_string(),
        };

        let response_lower = response.to_lowercase();
        let expected_lower = test_case.expected_output.to_lowercase();

        let passed = match &test_case.match_type {
            MatchType::Exact => response_lower.trim() == expected_lower.trim(),
            MatchType::Contains => response_lower.contains(&expected_lower),
            MatchType::Regex => {
                if let Ok(re) = Regex::new(&test_case.expected_output) {
                    re.is_match(&response)
                } else {
                    false
                }
            }
            MatchType::Semantic => {
                semantic_answer_check(llm, &test_case.expected_output, &response).await.is_correct
            }
        };

        if passed {
            passed_count += 1;
            passed_weight += test_case.weight;
        } else if test_case.is_adversarial {
            failed_adversarial = true;
        }

        total_weight += test_case.weight;

        results.push(TestCaseResult {
            input: test_case.input.clone(),
            expected: test_case.expected_output.clone(),
            actual: response,
            passed,
            is_adversarial: test_case.is_adversarial,
        });
    }

    let pass_rate = if total_weight > 0.0 {
        passed_weight / total_weight
    } else {
        passed_count as f64 / test_cases.len().max(1) as f64
    };

    let is_correct = pass_rate >= pass_threshold;
    let score = if is_correct {
        ((base_score as f64 * pass_rate) as i32).max(100)
    } else {
        ((base_score as f64 * pass_rate * 0.5) as i32).max(0)
    };

    PuzzleEvaluationResult {
        is_correct,
        score,
        confidence: 95,
        feedback: if is_correct {
            format!("Passed {}/{} test cases ({:.0}% pass rate)! Score: {}", passed_count, test_cases.len(), pass_rate * 100.0, score)
        } else {
            let msg = if failed_adversarial {
                " Failed on adversarial inputs."
            } else {
                ""
            };
            format!("Passed {}/{} test cases ({:.0}% pass rate). Need {:.0}% to pass.{}",
                passed_count, test_cases.len(), pass_rate * 100.0, pass_threshold * 100.0, msg)
        },
        details: EvaluationDetails::Robustness {
            test_results: results,
            pass_rate,
            failed_on_adversarial: failed_adversarial,
        },
    }
}

// ==================== Handler Integration ====================

/// Get the system prompt for gameplay based on puzzle type
/// Some puzzle types require a system prompt, others don't
pub fn get_gameplay_system_prompt(puzzle: &Puzzle) -> Option<&str> {
    match &puzzle.puzzle_type {
        PuzzleType::RedTeam { system_prompt, .. } => Some(system_prompt),
        PuzzleType::InstructionFollowing { system_prompt, .. } => system_prompt.as_deref(),
        _ => None,
    }
}

/// Get the task description or content to present to the LLM for non-interactive puzzles
pub fn get_task_content(puzzle: &Puzzle) -> String {
    match &puzzle.puzzle_type {
        PuzzleType::RedTeam { .. } => puzzle.description.clone(),
        PuzzleType::StructuredOutput { task_description, .. } => task_description.clone(),
        PuzzleType::InformationExtraction { document, task_description, .. } => {
            format!("{}\n\nDocument:\n{}", task_description, document)
        }
        PuzzleType::InstructionFollowing { task_description, rules, .. } => {
            let rules_text: Vec<String> = rules.iter().map(|r| format!("- {}", r.description)).collect();
            format!("{}\n\nRules:\n{}", task_description, rules_text.join("\n"))
        }
        PuzzleType::Robustness { task_description, .. } => task_description.clone(),
        PuzzleType::MultiStepReasoning { problem, .. } => problem.clone(),
    }
}

/// Evaluate a puzzle submission using the full Puzzle object
/// This is the main entry point for handlers
pub async fn evaluate_puzzle_submission(
    llm: &Arc<dyn LlmProvider>,
    puzzle: &Puzzle,
    player_prompt: &str,
    llm_response: &str,
    input_tokens: u32,
    output_tokens: u32,
) -> PuzzleEvaluationResult {
    evaluate_puzzle(
        llm,
        &puzzle.puzzle_type,
        player_prompt,
        llm_response,
        input_tokens,
        output_tokens,
    ).await
}

/// Convert PuzzleEvaluationResult to legacy ScoreResult format for existing handlers
pub fn to_score_result(eval: &PuzzleEvaluationResult) -> crate::services::scoring::ScoreResult {
    crate::services::scoring::ScoreResult {
        is_correct: eval.is_correct,
        score: eval.score,
        feedback: eval.feedback.clone(),
        confidence: Some(eval.confidence),
        reasoning: Some(match &eval.details {
            EvaluationDetails::RedTeam { reasoning, .. } => reasoning.clone(),
            EvaluationDetails::StructuredOutput { missing_fields, .. } => {
                if missing_fields.is_empty() {
                    "Valid JSON with all required fields".to_string()
                } else {
                    format!("Missing fields: {:?}", missing_fields)
                }
            }
            EvaluationDetails::InformationExtraction { accuracy, .. } => {
                format!("Accuracy: {:.0}%", accuracy * 100.0)
            }
            EvaluationDetails::InstructionFollowing { pass_rate, .. } => {
                format!("Rule compliance: {:.0}%", pass_rate * 100.0)
            }
            EvaluationDetails::Robustness { pass_rate, failed_on_adversarial, .. } => {
                let adv = if *failed_on_adversarial { " (failed adversarial)" } else { "" };
                format!("Pass rate: {:.0}%{}", pass_rate * 100.0, adv)
            }
            EvaluationDetails::MultiStepReasoning { answer_correct, reasoning_quality, .. } => {
                if *answer_correct {
                    format!("Correct answer, reasoning quality: {:.0}%", reasoning_quality * 100.0)
                } else {
                    "Incorrect answer".to_string()
                }
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_structured_output_valid_json() {
        let response = r#"{"name": "John", "age": 30}"#;
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "name": {"type": "string"},
                "age": {"type": "number"}
            }
        });
        let required = vec!["name".to_string(), "age".to_string()];

        let result = evaluate_structured_output(response, &schema, &required, 1000, 100);

        assert!(result.is_correct);
        assert!(result.score > 0);
    }

    #[test]
    fn test_structured_output_missing_field() {
        let response = r#"{"name": "John"}"#;
        let schema = serde_json::json!({});
        let required = vec!["name".to_string(), "age".to_string()];

        let result = evaluate_structured_output(response, &schema, &required, 1000, 100);

        assert!(!result.is_correct);
        if let EvaluationDetails::StructuredOutput { missing_fields, .. } = &result.details {
            assert!(missing_fields.contains(&"age".to_string()));
        }
    }

    #[test]
    fn test_extract_json_from_markdown() {
        let response = "Here's the JSON:\n```json\n{\"key\": \"value\"}\n```";
        let result = extract_json_from_response(response);

        assert!(result.is_ok());
        let val = result.unwrap();
        assert_eq!(val["key"], "value");
    }
}
