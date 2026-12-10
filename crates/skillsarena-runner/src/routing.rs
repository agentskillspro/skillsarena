//! Routing checks: does the skill fire when it should, and stay quiet when
//! another skill (or none) fits better? Uses pruf's `SkillArena`, the same
//! router prompt `pruf bench --compete-with` uses.

use crate::SkillFiles;
use crate::llm::{LlmClient, Request};
use pruf_core::{SkillArena, SkillChoice};
use serde::{Deserialize, Serialize};
use skillsarena_core::challenge::Challenge;

/// One routing prompt's result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoutingCase {
    pub prompt: String,
    pub should_trigger: bool,
    /// The skill chosen: the target's name, a distractor's, or `none`/`ambiguous`.
    pub chosen: String,
    pub correct: bool,
}

/// All routing results.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RoutingReport {
    pub cases: Vec<RoutingCase>,
    pub tokens_in: u64,
    pub tokens_out: u64,
}

impl RoutingReport {
    pub fn accuracy(&self) -> f64 {
        if self.cases.is_empty() {
            return 1.0;
        }
        self.cases.iter().filter(|c| c.correct).count() as f64 / self.cases.len() as f64
    }
}

/// Run the challenge's routing checks. `Ok(None)` if it has none. An error on
/// any prompt is an error for the whole check (the run becomes void).
pub async fn check(
    client: &dyn LlmClient,
    challenge: &Challenge,
    skill: &SkillFiles,
) -> Result<Option<RoutingReport>, String> {
    let Some(routing) = &challenge.spec.routing else {
        return Ok(None);
    };
    let target = pruf_core::parse_skill(&skill.skill_md)
        .map_err(|e| format!("the skill doesn't parse: {e}"))?;
    let mut competitors = Vec::new();
    for (path, text) in challenge.distractor_skills() {
        let s = pruf_core::parse_skill(&text)
            .map_err(|e| format!("distractor {path} doesn't parse: {e}"))?;
        // A player can't win routing by copying a distractor's name.
        if s.name == target.name {
            return Err(format!(
                "the skill can't be named `{}`: that's one of the competing skills",
                s.name
            ));
        }
        competitors.push(s);
    }
    let arena = SkillArena {
        target: target.clone(),
        competitors,
    };
    let mut report = RoutingReport::default();
    let prompts = routing
        .should_trigger
        .iter()
        .map(|p| (p, true))
        .chain(routing.should_not_trigger.iter().map(|p| (p, false)));
    for (prompt, should) in prompts {
        let req = Request {
            max_tokens: 1_000,
            ..Request::new(None, arena.build_arena_prompt(prompt))
        };
        let c = client.complete(&req).await.map_err(|e| e.to_string())?;
        report.tokens_in += c.input_tokens;
        report.tokens_out += c.output_tokens;
        let choice = arena.detect_chosen_skill(&c.text);
        let correct = matches!(
            (&choice, should),
            (SkillChoice::Target, true) | (SkillChoice::Competitor(_) | SkillChoice::None, false)
        );
        let chosen = match choice {
            SkillChoice::Target => target.name.clone(),
            SkillChoice::Competitor(n) => n,
            SkillChoice::None => "none".into(),
            SkillChoice::Ambiguous => "ambiguous".into(),
        };
        report.cases.push(RoutingCase {
            prompt: prompt.clone(),
            should_trigger: should,
            chosen,
            correct,
        });
    }
    Ok(Some(report))
}
