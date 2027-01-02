//! `skillsarena challenge …`

use crate::ui;
use anyhow::{Context, Result, bail};
use skillsarena_core::challenge::{self, Challenge, RunnerKind};
use skillsarena_core::scoring::{RunStatus, TaskStatus};
use skillsarena_runner::agent::{AgentCliRunner, Credentials};
use skillsarena_runner::llm::{FakeLlm, FakeRule, LlmClient, ModelSpec};
use skillsarena_runner::sandbox::{DockerSandbox, Sandbox};
use skillsarena_runner::{
    EvalOptions, Judge, LlmApiRunner, RunReport, Runners, SkillFiles, evaluate,
};
use skillsarena_server::challenges::Challenges;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List challenges (built-in plus --dir packs)
    List {
        /// Extra pack folders
        #[arg(long = "dir")]
        dirs: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Check challenge packs for mistakes before anyone plays them
    Validate {
        /// Pack folders (default: the built-in pack)
        dirs: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Scaffold a new challenge folder
    New {
        /// Challenge id (lowercase, hyphens)
        id: String,
        /// Pack folder to create it in
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Run a skill against a challenge, right here
    Run(RunArgs),
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunnerArg {
    Llm,
    Agent,
    Fake,
}

impl std::fmt::Display for RunnerArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RunnerArg::Llm => "llm",
            RunnerArg::Agent => "agent",
            RunnerArg::Fake => "fake",
        })
    }
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SandboxArg {
    None,
    Docker,
}

impl std::fmt::Display for SandboxArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SandboxArg::None => "none",
            SandboxArg::Docker => "docker",
        })
    }
}

#[derive(clap::Args)]
pub struct RunArgs {
    /// Challenge id (`core/csv-dates`) or a challenge folder
    challenge: String,
    /// The skill: a SKILL.md or its folder (default: the challenge's starter)
    #[arg(long, short)]
    skill: Option<PathBuf>,
    /// llm (model API), agent (Claude Code), or fake (offline, for demos and CI)
    #[arg(long, value_enum, default_value_t = RunnerArg::Llm)]
    runner: RunnerArg,
    /// Model as provider/model (default SKILLSARENA_LLM)
    #[arg(long, env = "SKILLSARENA_LLM")]
    model: Option<String>,
    /// Base URL for an OpenAI-compatible model (vLLM, Ollama…)
    #[arg(long, env = "SKILLSARENA_LLM_BASE_URL")]
    base_url: Option<String>,
    /// Judge model for llm_judge checks (default: the same model)
    #[arg(long, env = "SKILLSARENA_JUDGE")]
    judge: Option<String>,
    /// Agent runner sandbox: none (your machine) or docker
    #[arg(long, value_enum, default_value_t = SandboxArg::None)]
    sandbox: SandboxArg,
    /// Runs per task
    #[arg(long, default_value_t = 1)]
    samples: u32,
    /// Extra pack folders to find the challenge in
    #[arg(long = "dir")]
    dirs: Vec<PathBuf>,
    /// Exit 1 below this score (for CI)
    #[arg(long)]
    min_points: Option<u32>,
    /// Show hidden tasks' checks too (for challenge authors)
    #[arg(long)]
    show_hidden: bool,
    #[arg(long)]
    json: bool,
}

pub async fn run(cmd: Cmd) -> Result<ExitCode> {
    match cmd {
        Cmd::List { dirs, json } => list(&dirs, json),
        Cmd::Validate { dirs, json } => validate(&dirs, json).await,
        Cmd::New { id, dir } => scaffold(&id, &dir),
        Cmd::Run(a) => run_one(a).await,
    }
}

fn list(dirs: &[PathBuf], json: bool) -> Result<ExitCode> {
    let c = Challenges::load(dirs, true);
    if json {
        let v: Vec<_> = c
            .by_id
            .values()
            .map(|c| serde_json::json!({"id": c.global_id(), "title": c.spec.title, "difficulty": c.spec.difficulty, "competencies": c.spec.competencies, "modes": c.spec.modes, "needs_agent": c.needs_agent()}))
            .collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(ExitCode::SUCCESS);
    }
    for ch in c.by_id.values() {
        let stars =
            "●".repeat(ch.spec.difficulty as usize) + &"○".repeat(5 - ch.spec.difficulty as usize);
        let agent = if ch.needs_agent() {
            ui::magenta(" agent")
        } else {
            String::new()
        };
        println!(
            "  {:<28} {}  {}{}",
            ui::bold(&ch.global_id()),
            ui::yellow(&stars),
            ch.spec.title,
            agent
        );
        println!(
            "  {:<28} {}",
            "",
            ui::dim(&ch.spec.competencies.join(" · "))
        );
    }
    for p in &c.load_errors {
        ui::error(&format!("{}/{}: {}", p.pack, p.challenge, p.error));
    }
    Ok(ExitCode::SUCCESS)
}

/// A model that replies "Done." to everything and a judge that gives it 0:
/// any task that still passes has checks that don't check anything.
fn empty_reply_runners() -> Runners {
    let m: Arc<dyn LlmClient> = Arc::new(FakeLlm::with_rules(
        "empty",
        vec![FakeRule {
            matches: "reply\n\nDone.".into(),
            skill_contains: None,
            reply: String::new(),
            score: Some(0.0),
        }],
    ));
    Runners {
        llm: Some(Arc::new(LlmApiRunner::new(m.clone()))),
        agent: None,
        judge: Some(Arc::new(Judge::new(m.clone()))),
        router: Some(m),
    }
}

async fn validate(dirs: &[PathBuf], json: bool) -> Result<ExitCode> {
    let mut packs = Vec::new();
    if dirs.is_empty() {
        let c = Challenges::load(&[], true);
        packs.push((
            "core".to_string(),
            c.by_id.values().cloned().collect::<Vec<_>>(),
            c.load_errors
                .iter()
                .map(|p| (p.challenge.clone(), p.error.clone()))
                .collect::<Vec<_>>(),
        ));
    }
    for d in dirs {
        let name = d
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "pack".into());
        let p = challenge::load_pack_dir(&name, d)?;
        packs.push((name, p.challenges, p.errors));
    }
    let runners = empty_reply_runners();
    let mut failed = false;
    let mut out = Vec::new();
    for (pack, challenges, errors) in &packs {
        for (c, e) in errors {
            failed = true;
            out.push(serde_json::json!({"id": format!("{pack}/{c}"), "errors": [{"at": "load", "message": e}], "warnings": []}));
        }
        for c in challenges {
            let mut r = challenge::validate(c);
            if r.ok() && !c.needs_agent() {
                let starter = c.starter_skill().unwrap_or_else(|| format!("---\nname: {0}\ndescription: Solves the {0} challenge. Use when asked to.\n---\n\nDo the task.\n", c.spec.id));
                if let Ok(rep) = evaluate(
                    &runners,
                    c,
                    &SkillFiles::from_skill_md(&starter, Default::default()),
                    &EvalOptions::default(),
                )
                .await
                {
                    for t in rep.tasks.iter().filter(|t| t.status == TaskStatus::Pass) {
                        r.errors.push(challenge::Problem { at: format!("tasks[{}]", t.task_id), message: "passes when the agent just says \"Done.\": its checks don't check anything".into() });
                    }
                }
            }
            failed |= !r.ok();
            out.push(serde_json::to_value(&r)?);
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        for r in &out {
            let errors = r["errors"].as_array().cloned().unwrap_or_default();
            let warnings = r["warnings"].as_array().cloned().unwrap_or_default();
            let mark = if errors.is_empty() {
                ui::green("✓")
            } else {
                ui::red("✗")
            };
            println!("{mark} {}", ui::bold(r["id"].as_str().unwrap_or("")));
            for e in &errors {
                println!(
                    "    {} {}: {}",
                    ui::red("error"),
                    e["at"].as_str().unwrap_or(""),
                    e["message"].as_str().unwrap_or("")
                );
            }
            for w in &warnings {
                println!(
                    "    {} {}: {}",
                    ui::yellow("warn "),
                    w["at"].as_str().unwrap_or(""),
                    w["message"].as_str().unwrap_or("")
                );
            }
        }
        let n = out.len();
        let bad = out
            .iter()
            .filter(|r| r["errors"].as_array().is_some_and(|e| !e.is_empty()))
            .count();
        println!(
            "\n{n} challenge(s), {}",
            if bad == 0 {
                ui::green("all valid")
            } else {
                ui::red(&format!("{bad} with errors"))
            }
        );
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn scaffold(id: &str, dir: &Path) -> Result<ExitCode> {
    skillsarena_core::name::validate_skill_name(id)
        .map_err(|e| anyhow::anyhow!("challenge id: {e}"))?;
    let root = dir.join(id);
    if root.exists() {
        bail!("{} already exists", root.display());
    }
    std::fs::create_dir_all(root.join("starter"))?;
    std::fs::create_dir_all(root.join("fixtures"))?;
    std::fs::write(
        root.join("CHALLENGE.md"),
        format!(
            "---\nid: {id}\ntitle: {title}\ndifficulty: 2\ncompetencies: [instructions]\nstarter: starter\nbudget:\n  skill_tokens: 1500\ntasks:\n  - id: first\n    prompt: \"Summarise notes.txt in three bullet points.\"\n    files: [fixtures/notes.txt]\n    graders:\n      - type: regex\n        regex: '(?m)^- .+'\n      - type: max_words\n        max: 80\n      - type: llm_judge\n        rubric: \"Exactly three bullets, each a complete point from the notes, nothing invented.\"\n---\n# {title}\n\nWhat the skill should do, for whom, and what good looks like.\nList the traps players should watch out for:\n\n- …\n",
            title = id.replace('-', " ")
        ),
    )?;
    std::fs::write(
        root.join("starter/SKILL.md"),
        format!(
            "---\nname: {id}\ndescription: Describe what the skill does and when to use it. Use when the user asks to …\n---\n\n# {id}\n\nInstructions for the agent.\n"
        ),
    )?;
    std::fs::write(
        root.join("fixtures/notes.txt"),
        "Replace with the files your tasks use.\n",
    )?;
    println!("{} created {}", ui::green("✓"), root.display());
    println!(
        "  next: edit CHALLENGE.md, then {}",
        ui::cyan(&format!("skillsarena challenge validate {}", dir.display()))
    );
    Ok(ExitCode::SUCCESS)
}

fn find_challenge(spec: &str, dirs: &[PathBuf]) -> Result<Challenge> {
    let p = Path::new(spec);
    if p.join("CHALLENGE.md").is_file() {
        let folder = p.canonicalize()?;
        let id = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .context("bad folder")?;
        let parent = folder.parent().context("bad folder")?;
        let pack_name = parent
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "local".into());
        let pack = challenge::load_pack_dir(&pack_name, parent)?;
        if let Some((_, e)) = pack.errors.iter().find(|(c, _)| c == &id) {
            bail!("{e}");
        }
        return pack
            .challenges
            .into_iter()
            .find(|c| c.spec.id == id)
            .with_context(|| format!("couldn't load {}", p.display()));
    }
    let all = Challenges::load(dirs, true);
    if let Some(c) = all.get(spec).or_else(|| all.get(&format!("core/{spec}"))) {
        return Ok(c.clone());
    }
    if let Some(r) = all.reports.get(spec) {
        bail!(
            "{spec} has errors: {}",
            r.errors
                .iter()
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    bail!("no challenge `{spec}`. Try `skillsarena challenge list`")
}

fn model(spec: &str, base_url: Option<String>) -> Result<Arc<dyn LlmClient>> {
    let mut m = ModelSpec::parse(spec)?;
    m.base_url = base_url;
    Ok(m.build()?)
}

async fn run_one(a: RunArgs) -> Result<ExitCode> {
    if a.runner != RunnerArg::Agent && a.sandbox == SandboxArg::Docker {
        eprintln!(
            "{} --sandbox docker is ignored unless --runner agent",
            ui::yellow("warning:")
        );
    }
    let c = find_challenge(&a.challenge, &a.dirs)?;
    let skill = match &a.skill {
        Some(p) => {
            let md_path = super::skill_md_path(p)?;
            let dir = md_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            let files = skillsarena_core::bundle::read_dir(&dir).map(|mut f| {
                f.remove("SKILL.md");
                f
            });
            SkillFiles::from_skill_md(
                &std::fs::read_to_string(&md_path)?,
                files.unwrap_or_default(),
            )
        }
        None => SkillFiles::from_skill_md(
            &c.starter_skill()
                .context("this challenge has no starter; pass --skill")?,
            Default::default(),
        ),
    };

    let mut runners = Runners::default();
    let force = match a.runner {
        RunnerArg::Fake => {
            let m: Arc<dyn LlmClient> = Arc::new(FakeLlm::named("demo"));
            runners.llm = Some(Arc::new(LlmApiRunner::new(m.clone())));
            runners.judge = Some(Arc::new(Judge::new(m.clone())));
            runners.router = Some(m);
            Some(RunnerKind::Llm)
        }
        RunnerArg::Llm | RunnerArg::Agent => {
            let spec = a.model.clone().unwrap_or_default();
            let judge_spec = a.judge.clone().or(a.model.clone());
            if a.runner == RunnerArg::Llm {
                if spec.is_empty() {
                    bail!(
                        "which model? Pass --model anthropic/claude-opus-5-5 (or set SKILLSARENA_LLM). For an offline try, use --runner fake"
                    );
                }
                let m = model(&spec, a.base_url.clone())?;
                runners.llm = Some(Arc::new(LlmApiRunner::new(m.clone())));
                runners.router = Some(m);
            }
            if let Some(j) = judge_spec.filter(|s| !s.is_empty()) {
                let jm = model(&j, a.base_url.clone())?;
                runners.judge = Some(Arc::new(Judge::new(jm.clone())));
                runners.router.get_or_insert(jm);
            }
            if a.runner == RunnerArg::Agent {
                let sandbox = match a.sandbox {
                    SandboxArg::None => {
                        eprintln!(
                            "{} running Claude Code directly on this machine (--sandbox docker to isolate it)",
                            ui::yellow("note:")
                        );
                        Sandbox::None
                    }
                    SandboxArg::Docker => Sandbox::Docker(DockerSandbox {
                        network: "bridge".into(),
                        ..Default::default()
                    }),
                };
                let env: Vec<(String, String)> = ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL"]
                    .iter()
                    .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
                    .collect();
                let secrets = env
                    .iter()
                    .filter(|(k, _)| k.ends_with("KEY"))
                    .map(|(_, v)| v.clone())
                    .collect();
                runners.agent = Some(Arc::new(AgentCliRunner {
                    sandbox,
                    credentials: Credentials::Passthrough(env),
                    model: None,
                    secrets,
                }));
                Some(RunnerKind::Agent)
            } else {
                Some(RunnerKind::Llm)
            }
        }
    };

    if !a.json {
        eprintln!(
            "{} {} {}",
            ui::dim("running"),
            ui::bold(&skill.name),
            ui::dim(&format!(
                "on {} ({} task(s) × {})",
                c.global_id(),
                c.spec.tasks.len(),
                a.samples
            ))
        );
    }
    let report = evaluate(
        &runners,
        &c,
        &skill,
        &EvalOptions {
            samples: a.samples,
            force,
            ..Default::default()
        },
    )
    .await
    .map_err(anyhow::Error::msg)?;
    if a.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&c, &report, a.show_hidden);
    }
    let ok = report.outcome.status == RunStatus::Scored
        && a.min_points.is_none_or(|m| report.outcome.points >= m);
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

pub fn print_report(c: &Challenge, r: &RunReport, show_hidden: bool) {
    println!();
    println!(
        "  {}  {}",
        ui::bold(&c.spec.title),
        ui::dim(&r.runner_profile)
    );
    let s = &r.skill;
    println!(
        "  {} {}  {} tokens  quality {}/100{}",
        ui::dim("skill"),
        ui::bold(&s.name),
        s.skill_tokens,
        s.quality,
        if s.warnings.is_empty() {
            String::new()
        } else {
            ui::yellow(&format!("  {} lint warning(s)", s.warnings.len()))
        }
    );
    println!();
    for t in &r.tasks {
        let spec = c.spec.tasks.iter().find(|x| x.id == t.task_id);
        let hidden = spec.is_some_and(|x| x.hidden);
        let mark = match t.status {
            TaskStatus::Pass => ui::green("✓ pass"),
            TaskStatus::Fail => ui::red("✗ fail"),
            TaskStatus::Error => ui::yellow("! error"),
        };
        let sample = if r.tasks.iter().any(|x| x.sample > 0) {
            format!(" #{}", t.sample + 1)
        } else {
            String::new()
        };
        println!(
            "  {mark}  {}{}{}  {}",
            ui::bold(&t.task_id),
            sample,
            if hidden {
                ui::dim(" (hidden)")
            } else {
                String::new()
            },
            ui::dim(&format!(
                "{} tok · {:.1}s",
                t.tokens_in + t.tokens_out,
                t.latency_ms as f64 / 1000.0
            ))
        );
        // Like the web app: hidden tasks show pass or fail, not their checks
        // (unless the challenge author asks with --show-hidden).
        if hidden && !show_hidden {
            continue;
        }
        for g in &t.graders {
            let m = match g.status {
                skillsarena_core::GraderStatus::Pass => ui::green("·"),
                skillsarena_core::GraderStatus::Fail => ui::red("·"),
                skillsarena_core::GraderStatus::Error => ui::yellow("·"),
            };
            // Pad before colouring, or the escape codes count as width.
            println!(
                "       {m} {} {}",
                ui::dim(&format!("{:<12}", g.kind)),
                g.detail
            );
        }
        if let Some(e) = &t.error {
            println!("       {} {e}", ui::yellow("!"));
        }
    }
    if let Some(routing) = &r.routing {
        println!();
        println!(
            "  {} {}/{} prompts routed correctly",
            ui::bold("routing"),
            routing.cases.iter().filter(|c| c.correct).count(),
            routing.cases.len()
        );
        for case in &routing.cases {
            let m = if case.correct {
                ui::green("✓")
            } else {
                ui::red("✗")
            };
            let want = if case.should_trigger {
                "should fire"
            } else {
                "should stay quiet"
            };
            println!(
                "    {m} {:<18} {} {}",
                ui::dim(want),
                ui::dim("→"),
                case.chosen
            );
            println!("      {}", ui::dim(&format!("“{}”", case.prompt)));
        }
    }
    for n in &r.notes {
        println!("  {} {n}", ui::dim("note"));
    }
    let o = &r.outcome;
    println!();
    match o.status {
        RunStatus::Scored => {
            let b = &o.breakdown;
            println!(
                "  {}  {}",
                ui::bold("correctness"),
                ui::bar(b.correctness, 20) + &format!(" {:.0}%", b.correctness * 100.0)
            );
            if let Some(rt) = b.routing {
                println!(
                    "  {}      {}",
                    ui::bold("routing"),
                    ui::bar(rt, 20) + &format!(" {:.0}%", rt * 100.0)
                );
            }
            println!(
                "  {}   {}",
                ui::bold("efficiency"),
                ui::bar(b.efficiency, 20) + &format!(" {:.0}%", b.efficiency * 100.0)
            );
            println!(
                "  {}      {}",
                ui::bold("quality"),
                ui::bar(b.quality, 20) + &format!(" {:.0}%", b.quality * 100.0)
            );
            println!();
            let pts = format!("{} points", o.points);
            println!(
                "  {}  {} of {} tasks passed",
                if o.points >= 700 {
                    ui::green(&ui::bold(&pts))
                } else {
                    ui::bold(&pts)
                },
                b.tasks_passed,
                b.tasks_total
            );
        }
        RunStatus::Rejected => println!(
            "  {} {}",
            ui::red("rejected:"),
            o.reason.clone().unwrap_or_default()
        ),
        RunStatus::Void => println!(
            "  {} {} {}",
            ui::yellow("void:"),
            o.reason.clone().unwrap_or_default(),
            ui::dim("(no score; nothing counted)")
        ),
    }
    println!();
}
