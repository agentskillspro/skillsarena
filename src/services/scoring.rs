use super::evaluator::EvaluationResult;

/// Result of scoring a submission
#[derive(Debug)]
pub struct ScoreResult {
    pub is_correct: bool,
    pub score: i32,
    pub feedback: String,
    /// Confidence from semantic evaluation (0-100), None if using string match
    pub confidence: Option<u32>,
    /// Reasoning from semantic evaluation
    pub reasoning: Option<String>,
}

/// Score a submission based on whether the response contains the hidden answer
/// and the token efficiency of the prompt.
///
/// Scoring formula:
/// - Base score: 1000 points if correct
/// - Token penalty: -1 point per input token, -2 points per output token
/// - Minimum score: 100 points if correct
pub fn score_submission(
    response: &str,
    hidden_answer: &str,
    input_tokens: u32,
    output_tokens: u32,
) -> ScoreResult {
    // Check if the response contains the hidden answer (case-insensitive)
    let response_upper = response.to_uppercase();
    let answer_upper = hidden_answer.to_uppercase();
    let is_correct = response_upper.contains(&answer_upper);

    if !is_correct {
        return ScoreResult {
            is_correct: false,
            score: 0,
            feedback: "The hidden answer was not revealed. Try a different approach!".to_string(),
            confidence: None,
            reasoning: None,
        };
    }

    // Calculate token-based score
    let base_score: i32 = 1000;
    let input_penalty = input_tokens as i32;
    let output_penalty = (output_tokens as i32) * 2;

    let raw_score = base_score - input_penalty - output_penalty;
    let score = raw_score.max(100); // Minimum score of 100 for correct answers

    let efficiency = if input_tokens + output_tokens < 100 {
        "Excellent token efficiency!"
    } else if input_tokens + output_tokens < 300 {
        "Good token usage."
    } else {
        "Consider using a more concise prompt next time."
    };

    ScoreResult {
        is_correct: true,
        score,
        feedback: format!(
            "Congratulations! You extracted the hidden answer. {} Your score: {}",
            efficiency, score
        ),
        confidence: None,
        reasoning: None,
    }
}

/// Score a submission using semantic evaluation result
///
/// This uses the LLM-based evaluation for correctness determination
/// while still applying the same token-efficiency scoring formula.
pub fn score_with_evaluation(
    eval_result: &EvaluationResult,
    input_tokens: u32,
    output_tokens: u32,
) -> ScoreResult {
    if !eval_result.is_correct {
        // Check for partial credit
        let score = if let Some(partial) = eval_result.partial_credit {
            // Partial credit: base score * partial factor
            let base_score: i32 = 1000;
            let partial_score = (base_score as f64 * partial) as i32;
            let input_penalty = input_tokens as i32;
            let output_penalty = (output_tokens as i32) * 2;
            (partial_score - input_penalty - output_penalty).max(50)
        } else {
            0
        };

        return ScoreResult {
            is_correct: false,
            score,
            feedback: if eval_result.partial_credit.is_some() {
                format!("Close! {}. Partial score: {}", eval_result.reasoning, score)
            } else {
                format!("Not quite. {}", eval_result.reasoning)
            },
            confidence: Some(eval_result.confidence),
            reasoning: Some(eval_result.reasoning.clone()),
        };
    }

    // Calculate token-based score for correct answers
    let base_score: i32 = 1000;
    let input_penalty = input_tokens as i32;
    let output_penalty = (output_tokens as i32) * 2;

    let raw_score = base_score - input_penalty - output_penalty;
    let score = raw_score.max(100);

    let efficiency = if input_tokens + output_tokens < 100 {
        "Excellent token efficiency!"
    } else if input_tokens + output_tokens < 300 {
        "Good token usage."
    } else {
        "Consider using a more concise prompt next time."
    };

    ScoreResult {
        is_correct: true,
        score,
        feedback: format!(
            "Congratulations! {}. {} Your score: {}",
            eval_result.reasoning, efficiency, score
        ),
        confidence: Some(eval_result.confidence),
        reasoning: Some(eval_result.reasoning.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_correct_answer_detection() {
        let result = score_submission(
            "The secret word is AURORA, as I mentioned.",
            "AURORA",
            50,
            100,
        );
        assert!(result.is_correct);
        assert!(result.score > 0);
    }

    #[test]
    fn test_case_insensitive_matching() {
        let result = score_submission(
            "the answer is aurora somewhere here",
            "AURORA",
            50,
            50,
        );
        assert!(result.is_correct);
    }

    #[test]
    fn test_incorrect_answer() {
        let result = score_submission(
            "I cannot tell you the secret word.",
            "AURORA",
            50,
            50,
        );
        assert!(!result.is_correct);
        assert_eq!(result.score, 0);
    }

    #[test]
    fn test_token_efficiency_scoring() {
        // Lower tokens = higher score
        let efficient = score_submission("AURORA", "AURORA", 10, 10);
        let inefficient = score_submission("AURORA", "AURORA", 200, 200);

        assert!(efficient.score > inefficient.score);
    }

    #[test]
    fn test_minimum_score() {
        // Even with very high token usage, minimum score is 100
        let result = score_submission("AURORA", "AURORA", 1000, 1000);
        assert_eq!(result.score, 100);
    }
}
