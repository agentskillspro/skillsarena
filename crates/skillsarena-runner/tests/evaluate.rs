//! End-to-end: real challenges from the core pack, run through the runners
//! with a fake model and a fake `claude`, graded and scored.

use skillsarena_core::challenge::load_pack_dir;
#[cfg(unix)]
use skillsarena_core::challenge::{RunnerKind, load_pack_files};
use skillsarena_core::scoring::{RunStatus, TaskStatus};
#[cfg(unix)]
use skillsarena_runner::agent::{AgentCliRunner, BINARY_ENV, Credentials};
use skillsarena_runner::llm::{FakeLlm, FakeRule};
#[cfg(unix)]
use skillsarena_runner::sandbox::Sandbox;
use skillsarena_runner::{EvalOptions, Judge, LlmApiRunner, Runners, SkillFiles, evaluate};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

fn core_pack() -> skillsarena_core::Pack {
    load_pack_dir(
        "core",
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/core"),
    )
    .unwrap()
}

fn skill(md: &str) -> SkillFiles {
    SkillFiles::from_skill_md(md, BTreeMap::new())
}

const CONTACT_SKILL: &str = "---\nname: contact-card\ndescription: Turns email signatures, vCards and contact text into the CRM's contact-card JSON. Use when the user asks for a contact card.\n---\n\nReturn only JSON with name, title, company, phone, email. Unknown values are null.\n";

fn llm_runners(rules: Vec<FakeRule>) -> Runners {
    let model = Arc::new(FakeLlm::with_rules("test", rules));
    Runners {
        llm: Some(Arc::new(LlmApiRunner::new(model.clone()))),
        agent: None,
        judge: Some(Arc::new(Judge::new(model.clone()))),
        router: Some(model),
    }
}

#[tokio::test]
async fn llm_runner_scores_a_good_skill() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "contact-card")
        .unwrap();
    let runners = llm_runners(vec![
        FakeRule { matches: "Ada Lovelace".into(), skill_contains: None, reply: r#"{"name":"Ada Lovelace","title":"Head of Analytics","company":"Difference Engines Ltd.","phone":"+44 20 7946 0958","email":"ada@engines.example"}"#.into(), score: None },
        FakeRule { matches: "Grace Hopper".into(), skill_contains: None, reply: r#"{"name":"Grace Hopper","title":null,"company":null,"phone":null,"email":"grace@navy.example"}"#.into(), score: None },
        FakeRule { matches: "vCard".into(), skill_contains: None, reply: r#"{"name":"Alan Turing","title":null,"company":null,"phone":"+44 161 496 0000","email":"alan@bletchley.example"}"#.into(), score: None },
    ]);
    let r = evaluate(&runners, c, &skill(CONTACT_SKILL), &EvalOptions::default())
        .await
        .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Scored, "{:?}", r.outcome);
    assert_eq!(r.outcome.breakdown.tasks_passed, 3, "{:#?}", r.tasks);
    assert!(r.outcome.points > 700, "{}", r.outcome.points);
    assert!(r.runner_profile.starts_with("llm:fake/"));
}

#[tokio::test]
async fn an_empty_reply_never_passes_any_core_challenge() {
    // The "always correct" class of bug: run every LLM-playable core challenge
    // with a model that just says "Done." No task may pass.
    let pack = core_pack();
    // An honest judge gives "Done." nothing.
    let runners = llm_runners(vec![FakeRule {
        matches: "reply\n\nDone.".into(),
        skill_contains: None,
        reply: String::new(),
        score: Some(0.0),
    }]);
    for c in pack.challenges.iter().filter(|c| !c.needs_agent()) {
        let starter = c.starter_skill().unwrap();
        let r = evaluate(&runners, c, &skill(&starter), &EvalOptions::default())
            .await
            .unwrap();
        for t in &r.tasks {
            assert_ne!(
                t.status,
                TaskStatus::Pass,
                "{} task {} passes on an empty reply: {:#?}",
                c.global_id(),
                t.task_id,
                t.graders
            );
        }
    }
}

#[tokio::test]
async fn judge_errors_void_the_run() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "release-notes")
        .unwrap();
    let ok = Arc::new(FakeLlm::with_rules("t", vec![]));
    let runners = Runners {
        llm: Some(Arc::new(LlmApiRunner::new(ok.clone()))),
        agent: None,
        judge: Some(Arc::new(Judge::new(Arc::new(FakeLlm::named("error"))))),
        router: Some(ok),
    };
    let r = evaluate(
        &runners,
        c,
        &skill(&c.starter_skill().unwrap()),
        &EvalOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Void);
    assert_eq!(r.outcome.points, 0);
}

#[tokio::test]
async fn rejected_skills_never_run() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "contact-card")
        .unwrap();
    let runners = llm_runners(vec![]);
    let r = evaluate(
        &runners,
        c,
        &skill("no frontmatter at all"),
        &EvalOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Rejected);
    assert!(r.tasks.is_empty());
    let huge = format!(
        "---\nname: contact-card\ndescription: Contact cards. Use when asked for a contact card.\n---\n{}",
        "word ".repeat(5000)
    );
    let r = evaluate(&runners, c, &skill(&huge), &EvalOptions::default())
        .await
        .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Rejected);
    assert!(r.outcome.reason.unwrap().contains("tokens"));
}

#[tokio::test]
async fn routing_is_scored_with_distractors() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "error-triage")
        .unwrap();
    let runners = llm_runners(vec![]);
    let focused = "---\nname: error-triage\ndescription: Triage a single production error or stack trace into category, severity and component. Use when the user pastes an error message, exception or stack trace and asks what it is or how bad it is.\n---\n\nReturn JSON.\n";
    let r = evaluate(&runners, c, &skill(focused), &EvalOptions::default())
        .await
        .unwrap();
    let routing = r.routing.expect("routing checked");
    assert_eq!(routing.cases.len(), 6);
    assert!(routing.accuracy() > 0.5, "{routing:#?}");
}

#[tokio::test]
async fn samples_multiply_runs() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "contact-card")
        .unwrap();
    let runners = llm_runners(vec![]);
    let r = evaluate(
        &runners,
        c,
        &skill(CONTACT_SKILL),
        &EvalOptions {
            samples: 3,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.tasks.len(), 9);
}

#[tokio::test]
async fn agent_challenges_need_the_agent_runner() {
    let pack = core_pack();
    let c = pack
        .challenges
        .iter()
        .find(|c| c.spec.id == "unit-tests")
        .unwrap();
    let runners = llm_runners(vec![]);
    let e = evaluate(
        &runners,
        c,
        &skill(&c.starter_skill().unwrap()),
        &EvalOptions::default(),
    )
    .await
    .unwrap_err();
    assert!(e.contains("agent runner"), "{e}");
}

#[cfg(unix)] // the fake agent is a shell script; the agent runner is Unix-only
fn agent_runners() -> Runners {
    // SAFETY-free: tests in this binary that use the agent all set the same value.
    unsafe_env();
    let model = Arc::new(FakeLlm::with_rules("t", vec![]));
    Runners {
        llm: None,
        agent: Some(Arc::new(AgentCliRunner {
            sandbox: Sandbox::None,
            credentials: Credentials::Passthrough(vec![]),
            model: None,
            secrets: vec![],
        })),
        judge: Some(Arc::new(Judge::new(model.clone()))),
        router: Some(model),
    }
}

#[cfg(unix)] // the fake agent is a shell script; the agent runner is Unix-only
fn unsafe_env() {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-agent/claude");
    // Every test sets the same value, so concurrent writes are benign.
    unsafe { std::env::set_var(BINARY_ENV, fake) };
}

#[cfg(unix)] // the fake agent is a shell script; the agent runner is Unix-only
const AGENT_CHALLENGE: &str = "---\nid: write-file\ntitle: Write a file\ndifficulty: 1\ncompetencies: [code]\nrunner:\n  prefer: agent\n  tools: [Write]\ntasks:\n  - id: hello\n    prompt: \"use the greeting skill to write hello.txt\"\n    graders:\n      - type: file_exists\n        path: hello.txt\n      - type: regex\n        path: hello.txt\n        regex: '^hello'\n      - type: command\n        run: \"grep -q world hello.txt && ! test -f check-only.txt || exit 1\"\n        files: [check/marker.txt]\n---\nWrite hello.txt.\n";

#[cfg(unix)] // the fake agent is a shell script; the agent runner is Unix-only
fn agent_challenge() -> skillsarena_core::Challenge {
    let p = load_pack_files(
        "t",
        vec![
            (
                "write-file/CHALLENGE.md".to_string(),
                AGENT_CHALLENGE.as_bytes().to_vec(),
            ),
            ("write-file/check/marker.txt".to_string(), b"x".to_vec()),
        ],
    );
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    p.challenges.into_iter().next().unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn agent_runner_grades_files_and_commands() {
    let runners = agent_runners();
    let c = agent_challenge();
    let good = "---\nname: greeting\ndescription: Writes greeting files. Use when the user asks for a greeting file.\n---\n\nFAKE-WRITE hello.txt hello world\\n\n";
    let r = evaluate(
        &runners,
        &c,
        &skill(good),
        &EvalOptions {
            force: Some(RunnerKind::Agent),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Scored, "{:#?}", r);
    assert_eq!(r.tasks[0].status, TaskStatus::Pass, "{:#?}", r.tasks[0]);
    assert_eq!(r.tasks[0].tokens_in, 1200);
    assert!(r.runner_profile.starts_with("agent:claude-code"));

    let wrong = good.replace("hello world", "hello there");
    let r = evaluate(&runners, &c, &skill(&wrong), &EvalOptions::default())
        .await
        .unwrap();
    assert_eq!(r.tasks[0].status, TaskStatus::Fail);
    let cmd = r.tasks[0]
        .graders
        .iter()
        .find(|g| g.kind == "command")
        .unwrap();
    assert_eq!(cmd.status, skillsarena_core::GraderStatus::Fail);
}

#[cfg(unix)]
#[tokio::test]
async fn agent_errors_void_the_run() {
    let runners = agent_runners();
    let c = agent_challenge();
    let crash = "---\nname: greeting\ndescription: Writes greeting files. Use when the user asks for a greeting file.\n---\n\nFAKE-FAIL\n";
    let r = evaluate(&runners, &c, &skill(crash), &EvalOptions::default())
        .await
        .unwrap();
    assert_eq!(r.outcome.status, RunStatus::Void, "{:#?}", r.outcome);
}

#[cfg(unix)]
#[tokio::test]
async fn skill_that_never_fires_is_noted() {
    let runners = agent_runners();
    let c = agent_challenge();
    let unrelated = "---\nname: unrelated\ndescription: Does unrelated things. Use when asked about unrelated things.\n---\n\nFAKE-WRITE hello.txt hello world\\n\n";
    let r = evaluate(&runners, &c, &skill(unrelated), &EvalOptions::default())
        .await
        .unwrap();
    assert!(
        r.tasks[0].excerpt.contains("didn't invoke the skill"),
        "{}",
        r.tasks[0].excerpt
    );
    assert_eq!(r.tasks[0].status, TaskStatus::Fail);
}
