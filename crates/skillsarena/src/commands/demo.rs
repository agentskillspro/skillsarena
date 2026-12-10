//! `skillsarena admin demo`: fill a data folder with a believable arena
//! (colleagues, published skills, Daily and Ladder results, Showdown games,
//! head-to-head history) using the offline fake model. For screenshots, demos
//! and trying the UI without an API key. Everything goes through the real
//! server code, so what you see is what a real arena would show.

use crate::ui;
use anyhow::Result;
use skillsarena_runner::llm::{FakeLlm, FakeRule, LlmClient};
use skillsarena_runner::{Judge, LlmApiRunner, Runners};
use skillsarena_server::config::{Config, Source};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const REPLIES: &str = include_str!("../../demo/replies.json");

struct Person {
    handle: &'static str,
    name: &'static str,
    /// Their contact-card skill body; "JSON only" is what the fake model rewards.
    card: &'static str,
    csv: &'static str,
}

const PEOPLE: &[Person] = &[
    Person {
        handle: "priya",
        name: "Priya Raman",
        card: "Reply with JSON only: name, title, company, phone, email. Unknown values are null; never guess. Drop honorifics like Dr. from names.",
        csv: "Rewrite every date as YYYY-MM-DD. Infer the format from the header and other rows; flag dates you can't disambiguate.",
    },
    Person {
        handle: "marco",
        name: "Marco Bianchi",
        card: "Return the five CRM fields as JSON. Use null for anything missing.",
        csv: "Convert dates to YYYY-MM-DD and return out.csv.",
    },
    Person {
        handle: "lee",
        name: "Lee Okafor",
        card: "Make a contact card with the person's details. Format it nicely as JSON.",
        csv: "Fix the dates and return the file.",
    },
    Person {
        handle: "sam",
        name: "Sam Kowalski",
        card: "Extract the contact details and return them.",
        csv: "Normalise dates.",
    },
    Person {
        handle: "ana",
        name: "Ana Souza",
        card: "Reply with JSON only. Keys: name, title, company, phone, email. Phone in international format.",
        csv: "Dates become YYYY-MM-DD; keep every other column untouched.",
    },
];

fn card_skill(body: &str) -> String {
    format!(
        "---\nname: contact-card\ndescription: Turns email signatures, vCards and pasted contact text into the CRM's contact-card JSON. Use when the user asks for a contact card or to structure someone's contact details.\n---\n\n# Contact card\n\n{body}\n"
    )
}

fn csv_skill(body: &str) -> String {
    format!(
        "---\nname: csv-dates\ndescription: Normalises dates in CSV exports to ISO 8601. Use when the user asks to clean, fix or standardise dates in a CSV or spreadsheet export.\n---\n\n# CSV dates\n\n{body}\n"
    )
}

#[derive(clap::Args)]
pub struct Args {
    /// The data folder to fill (created if missing). Serve it afterwards with
    /// `skillsarena serve --data-dir <it>`.
    #[arg(long)]
    data_dir: PathBuf,
}

pub async fn run(a: Args) -> Result<ExitCode> {
    std::fs::create_dir_all(&a.data_dir)?;
    let replies_path = a.data_dir.join("demo-replies.json");
    std::fs::write(&replies_path, REPLIES)?;
    let rules: Vec<FakeRule> = serde_json::from_str(REPLIES)?;
    let model: Arc<dyn LlmClient> = Arc::new(FakeLlm::with_rules("demo", rules));
    let runners = Runners {
        llm: Some(Arc::new(LlmApiRunner::new(model.clone()))),
        agent: None,
        judge: Some(Arc::new(Judge::new(model.clone()))),
        router: Some(model),
    };

    // Seed in connected mode (so each colleague acts as themselves) on a
    // private port; the data folder then serves fine in either mode.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let origin = format!("http://127.0.0.1:{port}");
    let mut env = BTreeMap::new();
    env.insert("DATA_DIR".to_string(), a.data_dir.display().to_string());
    env.insert("AUTH_MODE".into(), "connected".into());
    env.insert("PUBLIC_URL".into(), origin.clone());
    env.insert("AUTH_PROVIDERS".into(), "agentskillspro".into());
    let cfg = Config::from_source(&Source::from_parts(None, env)?)?;
    let pool = skillsarena_server::db::connect(&cfg.database_url).await?;
    let state = skillsarena_server::state::build_with_pool(cfg, pool, Some(runners)).await?;
    skillsarena_server::jobs::start(state.clone()).await?;
    let service = skillsarena_server::app(state.clone())
        .into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });

    // Everyone plays the contact card today.
    sqlx::query("INSERT INTO daily_challenges (day, challenge_id) VALUES ($1, 'core/contact-card') ON CONFLICT (day) DO UPDATE SET challenge_id = 'core/contact-card'")
        .bind(skillsarena_server::db::today())
        .execute(&state.db)
        .await?;

    let http = reqwest::Client::new();
    let mut ids = Vec::new();
    for p in PEOPLE {
        let uid = skillsarena_server::auth::provision(
            &state,
            &skillsarena_server::auth::Identity {
                provider: "oidc",
                issuer: "https://demo.invalid".into(),
                subject: p.handle.into(),
                email: Some(format!("{}@acme.example", p.handle)),
                name: Some(p.name.into()),
                preferred_username: Some(p.handle.into()),
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!(e.message))?;
        let cookie = skillsarena_server::auth::start_session(&state, &uid)
            .await
            .map_err(|e| anyhow::anyhow!(e.message))?;
        let cookie = cookie.split(';').next().unwrap_or_default().to_string();
        let post = |path: &'static str, body: serde_json::Value| {
            http.post(format!("{origin}{path}"))
                .header("cookie", cookie.clone())
                .header("origin", origin.clone())
                .json(&body)
                .send()
        };
        for (md, name) in [
            (card_skill(p.card), "contact-card"),
            (csv_skill(p.csv), "csv-dates"),
        ] {
            let r = post("/v1/skills", serde_json::json!({"skill_md": md})).await?;
            anyhow::ensure!(
                r.status().is_success(),
                "publishing {name} for @{}: {}",
                p.handle,
                r.text().await?
            );
        }
        post(
            "/v1/daily/submit",
            serde_json::json!({"skill_md": card_skill(p.card)}),
        )
        .await?;
        for cid in [
            "core/contact-card",
            "core/csv-dates",
            "core/meeting-actions",
        ] {
            let md = if cid.ends_with("csv-dates") {
                csv_skill(p.csv)
            } else {
                card_skill(p.card)
            };
            post(
                "/v1/ladder/submit",
                serde_json::json!({"challenge_id": cid, "skill_md": md}),
            )
            .await?;
        }
        ids.push((p.handle, uid));
        eprint!(".");
    }

    // Wait for the queue to drain.
    for _ in 0..600 {
        let pending: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM runs WHERE status IN ('queued', 'running')")
                .fetch_one(&state.db)
                .await?;
        if pending == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // A little head-to-head history.
    let pairs: [(usize, usize, i64, i64); 5] = [
        (0, 1, 940, 610),
        (2, 0, 420, 905),
        (4, 3, 880, 300),
        (1, 4, 760, 790),
        (3, 2, 350, 330),
    ];
    for (i, (a_i, b_i, best_a, best_b)) in pairs.iter().enumerate() {
        let (a, b) = (&ids[*a_i].1, &ids[*b_i].1);
        let mid = skillsarena_server::db::id("lvm");
        let winner = if (*best_a - *best_b).abs() < 1 {
            "draw"
        } else if best_a > best_b {
            "a"
        } else {
            "b"
        };
        let at = skillsarena_server::db::in_secs(-3600 * (i as i64 + 1));
        sqlx::query("INSERT INTO live_matches (id, challenge_id, player_a, player_b, status, best_a, best_b, winner, started_at, ends_at, ended_at) VALUES ($1, 'core/contact-card', $2, $3, 'done', $4, $5, $6, $7, $7, $7)")
            .bind(&mid)
            .bind(a)
            .bind(b)
            .bind(*best_a)
            .bind(*best_b)
            .bind(winner)
            .bind(&at)
            .execute(&state.db)
            .await?;
        let outcome = skillsarena_core::elo::Outcome::compare(*best_a as f64, *best_b as f64, 0.0);
        skillsarena_server::ratings::pairwise(&state.db, "user", a, b, "live", outcome, &mid)
            .await?;
    }

    let runs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
        .fetch_one(&state.db)
        .await?;
    let games: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM showdown_matches")
        .fetch_one(&state.db)
        .await?;
    eprintln!();
    println!(
        "{} demo arena ready in {}",
        ui::green("✓"),
        a.data_dir.display()
    );
    println!(
        "  {} colleagues, {} published skills, {runs} runs, {games} Showdown games",
        PEOPLE.len(),
        PEOPLE.len() * 2
    );
    println!();
    println!("  serve it (solo mode, offline model):");
    println!(
        "  {}",
        ui::cyan(&format!(
            "SKILLSARENA_LLM=fake/demo SKILLSARENA_FAKE_REPLIES={} skillsarena serve --data-dir {}",
            replies_path.display(),
            a.data_dir.display()
        ))
    );
    Ok(ExitCode::SUCCESS)
}
