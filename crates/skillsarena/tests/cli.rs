//! The CLI, run as a real process.

use assert_cmd::Command;
use predicates::prelude::*;

fn bin() -> Command {
    let mut c = Command::cargo_bin("skillsarena").unwrap();
    c.env("NO_COLOR", "1").env_remove("SKILLSARENA_LLM").env(
        "SKILLSARENA_HOME",
        std::env::temp_dir().join("skillsarena-cli-test-home"),
    );
    c
}

#[test]
fn validates_the_builtin_pack() {
    bin()
        .args(["challenge", "validate"])
        .assert()
        .success()
        .stdout(predicate::str::contains("all valid"));
}

#[test]
fn catches_a_broken_pack() {
    let dir = tempfile::tempdir().unwrap();
    let c = dir.path().join("bad");
    std::fs::create_dir_all(&c).unwrap();
    // Grades nothing real: an empty reply passes it.
    std::fs::write(c.join("CHALLENGE.md"), "---\nid: bad\ntitle: Bad\ndifficulty: 1\ncompetencies: [x]\ntasks:\n  - id: t\n    prompt: hi\n    graders:\n      - type: not_contains\n        value: secret\n---\nBrief.\n").unwrap();
    bin()
        .args(["challenge", "validate"])
        .arg(dir.path())
        .assert()
        .code(1)
        .stdout(predicate::str::contains("checks don't check anything"));
}

#[test]
fn scaffolds_a_valid_challenge() {
    let dir = tempfile::tempdir().unwrap();
    bin()
        .args(["challenge", "new", "summarise-notes", "--dir"])
        .arg(dir.path())
        .assert()
        .success();
    bin()
        .args(["challenge", "validate"])
        .arg(dir.path())
        .assert()
        .success();
}

#[test]
fn runs_a_challenge_offline_with_json() {
    let out = bin()
        .args([
            "challenge",
            "run",
            "core/contact-card",
            "--runner",
            "fake",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["challenge_id"], "core/contact-card");
    assert_eq!(v["outcome"]["status"], "scored");
    assert_eq!(v["tasks"].as_array().unwrap().len(), 3);
}

#[test]
fn min_points_fails_ci() {
    bin()
        .args([
            "challenge",
            "run",
            "contact-card",
            "--runner",
            "fake",
            "--min-points",
            "900",
        ])
        .assert()
        .code(1);
}

#[test]
fn lint_checks_budget() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("SKILL.md"),
        format!(
            "---\nname: big\ndescription: A big skill. Use when testing budgets.\n---\n{}",
            "word ".repeat(3000)
        ),
    )
    .unwrap();
    bin().arg("lint").arg(dir.path()).assert().success();
    bin()
        .arg("lint")
        .arg(dir.path())
        .args(["--challenge", "contact-card"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("allows 1000"));
}

#[test]
fn challenge_run_rejects_an_unknown_sandbox() {
    bin()
        .args([
            "challenge",
            "run",
            "contact-card",
            "--runner",
            "agent",
            "--sandbox",
            "dokcer",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid value 'dokcer'"))
        .stderr(predicate::str::contains("[possible values: none, docker]"));
}

#[test]
fn sandbox_docker_is_ignored_without_agent_runner() {
    bin()
        .args([
            "challenge",
            "run",
            "contact-card",
            "--runner",
            "fake",
            "--sandbox",
            "docker",
            "--json",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("ignored"));
}

#[test]
fn llm_runner_needs_a_model() {
    bin()
        .args(["challenge", "run", "contact-card"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("which model"));
}
