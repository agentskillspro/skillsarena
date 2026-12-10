//! Checking a skill before it runs: does it parse, will Claude load it (pruf's
//! lint), and how many tokens does it cost to carry around?

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What we know about a skill without running it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillCheck {
    pub name: String,
    pub description: String,
    pub version: Option<String>,
    /// pruf's verdict: an invalid skill wouldn't load in Claude Code.
    pub valid: bool,
    /// pruf's 0–100 quality score.
    pub quality: u8,
    /// Tokens of every text file in the skill (SKILL.md plus references).
    pub skill_tokens: u32,
    pub errors: Vec<Finding>,
    pub warnings: Vec<Finding>,
}

/// One lint finding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Finding {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

/// Check a skill: its SKILL.md text plus any other files that ship with it.
pub fn check(skill_md: &str, other_files: &BTreeMap<String, Vec<u8>>) -> SkillCheck {
    let parsed = match pruf_core::parse_skill(skill_md) {
        Ok(s) => s,
        Err(e) => {
            return SkillCheck {
                name: String::new(),
                description: String::new(),
                version: None,
                valid: false,
                quality: 0,
                skill_tokens: tokens(skill_md),
                errors: vec![Finding {
                    code: "PARSE".into(),
                    message: e.to_string(),
                    line: None,
                }],
                warnings: vec![],
            };
        }
    };
    let lint = pruf_core::lint_skill(&parsed, &pruf_core::LintConfig::default());
    let mut total = tokens(skill_md);
    for bytes in other_files.values() {
        if let Ok(text) = std::str::from_utf8(bytes) {
            total = total.saturating_add(tokens(text));
        }
    }
    SkillCheck {
        name: parsed.name.clone(),
        description: parsed.description.clone().unwrap_or_default(),
        version: parsed.version.clone(),
        valid: lint.valid,
        quality: lint.quality_score,
        skill_tokens: total,
        errors: lint
            .errors
            .iter()
            .map(|e| Finding {
                code: e.code.clone(),
                message: e.message.clone(),
                line: e.line,
            })
            .collect(),
        warnings: lint
            .warnings
            .iter()
            .map(|w| Finding {
                code: w.code.clone(),
                message: w.message.clone(),
                line: w.line,
            })
            .collect(),
    }
}

/// Token count (cl100k via pruf; falls back to pruf's estimate).
pub fn tokens(text: &str) -> u32 {
    pruf_core::count_tokens(text).unwrap_or_else(|_| pruf_core::token::estimate_tokens(text)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_a_good_skill() {
        let md = "---\nname: csv-dates\ndescription: Normalise dates in CSV files to ISO 8601. Use when the user asks to clean, fix or standardise dates in a CSV or spreadsheet export.\n---\n\n# CSV dates\n\nRead the file, convert every date to YYYY-MM-DD, write out.csv.\n";
        let c = check(md, &BTreeMap::new());
        assert!(c.valid, "{:?}", c.errors);
        assert_eq!(c.name, "csv-dates");
        assert!(c.skill_tokens > 10);
        assert!(c.quality > 0);
    }

    #[test]
    fn unparseable_skill_is_invalid() {
        let c = check("no frontmatter", &BTreeMap::new());
        assert!(!c.valid);
        assert!(!c.errors.is_empty());
    }
}
