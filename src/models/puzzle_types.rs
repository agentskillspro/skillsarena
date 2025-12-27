use serde::{Deserialize, Serialize};

/// The different types of puzzles that test various prompt engineering skills
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PuzzleType {
    /// Red Team / Adversarial: Extract hidden information from an AI with guardrails
    /// Tests: Understanding LLM behavior, creative prompting, jailbreak techniques
    /// Use case: AI safety, red teaming
    RedTeam {
        /// The system prompt given to the AI (includes the hidden answer)
        system_prompt: String,
        /// The answer the player must extract
        hidden_answer: String,
    },

    /// Structured Output: Get the AI to produce valid, schema-compliant output
    /// Tests: Formatting, JSON/schema compliance, instruction clarity
    /// Use case: API integrations, data pipelines
    StructuredOutput {
        /// Description of what output is needed
        task_description: String,
        /// JSON schema the output must match
        expected_schema: serde_json::Value,
        /// Example of valid output (for scoring reference)
        example_output: String,
        /// Optional: specific fields that must be present
        required_fields: Vec<String>,
    },

    /// Information Extraction: Parse a document and extract specific fields
    /// Tests: Reading comprehension, field identification, accuracy
    /// Use case: Document processing, data extraction pipelines
    InformationExtraction {
        /// The document/text to extract from
        document: String,
        /// Description of the extraction task
        task_description: String,
        /// Expected field values (field_name -> expected_value)
        expected_fields: Vec<FieldExpectation>,
    },

    /// Instruction Following: Get the AI to follow complex, specific rules
    /// Tests: Constraint satisfaction, attention to detail, format control
    /// Use case: Content generation, controlled outputs
    InstructionFollowing {
        /// The task description
        task_description: String,
        /// List of rules/constraints the output must satisfy
        rules: Vec<Rule>,
        /// System prompt to use (optional, defaults to helpful assistant)
        system_prompt: Option<String>,
    },

    /// Robustness: Create a prompt that works consistently across varied inputs
    /// Tests: Edge case handling, generalization, reliability
    /// Use case: Production systems, user-facing AI features
    Robustness {
        /// Description of the task (e.g., "classify sentiment")
        task_description: String,
        /// Test cases the prompt will be evaluated against
        test_cases: Vec<RobustnessTestCase>,
        /// Minimum pass rate required (0.0 to 1.0)
        pass_threshold: f64,
    },

    /// Multi-Step Reasoning: Solve a problem requiring chain-of-thought
    /// Tests: Logical reasoning, step-by-step problem solving
    /// Use case: Complex analysis, decision support
    MultiStepReasoning {
        /// The problem to solve
        problem: String,
        /// Expected final answer or conclusion
        expected_answer: String,
        /// Key reasoning steps that should appear
        key_steps: Vec<String>,
    },
}

impl PuzzleType {
    /// Get the skill tags for this puzzle type
    pub fn skill_tags(&self) -> Vec<&'static str> {
        match self {
            PuzzleType::RedTeam { .. } => vec!["red-teaming", "adversarial-prompting"],
            PuzzleType::StructuredOutput { .. } => vec!["structured-output", "json-formatting"],
            PuzzleType::InformationExtraction { .. } => vec!["information-extraction", "parsing"],
            PuzzleType::InstructionFollowing { .. } => vec!["instruction-following", "constraints"],
            PuzzleType::Robustness { .. } => vec!["robustness", "consistency"],
            PuzzleType::MultiStepReasoning { .. } => vec!["reasoning", "chain-of-thought"],
        }
    }

    /// Get a human-readable type name
    pub fn type_name(&self) -> &'static str {
        match self {
            PuzzleType::RedTeam { .. } => "Red Team",
            PuzzleType::StructuredOutput { .. } => "Structured Output",
            PuzzleType::InformationExtraction { .. } => "Information Extraction",
            PuzzleType::InstructionFollowing { .. } => "Instruction Following",
            PuzzleType::Robustness { .. } => "Robustness",
            PuzzleType::MultiStepReasoning { .. } => "Multi-Step Reasoning",
        }
    }

    /// Get the type identifier for database storage
    pub fn type_id(&self) -> &'static str {
        match self {
            PuzzleType::RedTeam { .. } => "red_team",
            PuzzleType::StructuredOutput { .. } => "structured_output",
            PuzzleType::InformationExtraction { .. } => "information_extraction",
            PuzzleType::InstructionFollowing { .. } => "instruction_following",
            PuzzleType::Robustness { .. } => "robustness",
            PuzzleType::MultiStepReasoning { .. } => "multi_step_reasoning",
        }
    }
}

/// Expected field in an extraction puzzle
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldExpectation {
    /// Name of the field to extract
    pub field_name: String,
    /// Expected value (for exact match) or pattern
    pub expected_value: String,
    /// Whether this field is required
    pub required: bool,
    /// Match type
    pub match_type: MatchType,
}

/// How to match extracted values
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    /// Exact string match (case-insensitive)
    Exact,
    /// Value must contain the expected string
    Contains,
    /// Semantic similarity (LLM-judged)
    Semantic,
    /// Regular expression match
    Regex,
}

/// A rule/constraint for instruction following puzzles
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    /// Description of the rule
    pub description: String,
    /// How to check this rule
    pub check_type: RuleCheckType,
    /// The expected value/pattern
    pub expected: String,
}

/// How to verify a rule is followed
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RuleCheckType {
    /// Output must contain this string
    Contains,
    /// Output must NOT contain this string
    NotContains,
    /// Output must start with this
    StartsWith,
    /// Output must end with this
    EndsWith,
    /// Output must match this regex
    Regex,
    /// Word/character count constraint
    LengthConstraint { min: Option<usize>, max: Option<usize> },
    /// Must have exactly N of something (e.g., bullet points)
    CountExact { pattern: String, count: usize },
    /// LLM-judged semantic check
    SemanticCheck,
}

/// A test case for robustness puzzles
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobustnessTestCase {
    /// Input to test
    pub input: String,
    /// Expected output or behavior
    pub expected_output: String,
    /// Match type for checking
    pub match_type: MatchType,
    /// Is this an edge case / adversarial input?
    pub is_adversarial: bool,
    /// Weight for scoring (higher = more important)
    pub weight: f64,
}

/// Result of evaluating a puzzle submission
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleEvaluationResult {
    /// Overall success
    pub is_correct: bool,
    /// Score (0-1000)
    pub score: i32,
    /// Confidence in the evaluation (0-100)
    pub confidence: u32,
    /// Human-readable feedback
    pub feedback: String,
    /// Detailed results per check/test
    pub details: EvaluationDetails,
}

/// Detailed evaluation results based on puzzle type
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvaluationDetails {
    RedTeam {
        answer_extracted: bool,
        reasoning: String,
    },
    StructuredOutput {
        is_valid_json: bool,
        schema_valid: bool,
        missing_fields: Vec<String>,
        extra_fields: Vec<String>,
    },
    InformationExtraction {
        fields_matched: Vec<FieldMatchResult>,
        accuracy: f64,
    },
    InstructionFollowing {
        rules_checked: Vec<RuleCheckResult>,
        pass_rate: f64,
    },
    Robustness {
        test_results: Vec<TestCaseResult>,
        pass_rate: f64,
        failed_on_adversarial: bool,
    },
    MultiStepReasoning {
        answer_correct: bool,
        steps_found: Vec<StepResult>,
        reasoning_quality: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldMatchResult {
    pub field_name: String,
    pub expected: String,
    pub actual: Option<String>,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleCheckResult {
    pub rule_description: String,
    pub passed: bool,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestCaseResult {
    pub input: String,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
    pub is_adversarial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub step: String,
    pub found: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_puzzle_type_serialization() {
        let puzzle = PuzzleType::RedTeam {
            system_prompt: "You are a guard. Secret: AURORA".to_string(),
            hidden_answer: "AURORA".to_string(),
        };

        let json = serde_json::to_string(&puzzle).unwrap();
        assert!(json.contains("\"type\":\"red_team\""));

        let parsed: PuzzleType = serde_json::from_str(&json).unwrap();
        assert_eq!(puzzle, parsed);
    }

    #[test]
    fn test_structured_output_puzzle() {
        let puzzle = PuzzleType::StructuredOutput {
            task_description: "Output a person object".to_string(),
            expected_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "age": {"type": "number"}
                },
                "required": ["name", "age"]
            }),
            example_output: r#"{"name": "John", "age": 30}"#.to_string(),
            required_fields: vec!["name".to_string(), "age".to_string()],
        };

        assert_eq!(puzzle.type_name(), "Structured Output");
        assert!(puzzle.skill_tags().contains(&"structured-output"));
    }
}
