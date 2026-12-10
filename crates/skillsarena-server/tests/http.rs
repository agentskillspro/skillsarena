//! The server over HTTP: solo and connected modes, sign-in (OIDC against a
//! fake identity provider, AgentSkillsPro against a fake API, the CLI device
//! flow), CSRF, publishing, Showdown, the result cache and the game modes.

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use skillsarena_runner::llm::{FakeLlm, FakeRule, LlmClient};
use skillsarena_runner::{Judge, LlmApiRunner, Runners};
use skillsarena_server::config::{Config, Source};
use skillsarena_server::state::{AppState, build_with_pool};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const GOOD_CARD: &str = r#"{"name":"Ada Lovelace","title":"Head of Analytics","company":"Difference Engines Ltd.","phone":"+44 20 7946 0958","email":"ada@engines.example"}"#;
const ORIGIN: &str = "https://arena.test";

fn rules() -> Vec<FakeRule> {
    vec![
        // Only skills that say "JSON only" get the right answer: better skills score higher.
        FakeRule { matches: "Ada Lovelace".into(), skill_contains: Some("JSON only".into()), reply: GOOD_CARD.into(), score: None },
        FakeRule { matches: "Grace Hopper".into(), skill_contains: Some("JSON only".into()), reply: r#"{"name":"Grace Hopper","title":null,"company":null,"phone":null,"email":"grace@navy.example"}"#.into(), score: None },
        FakeRule { matches: "vCard".into(), skill_contains: Some("JSON only".into()), reply: r#"{"name":"Alan Turing","phone":"+44 161 496 0000","email":"alan@bletchley.example"}"#.into(), score: None },
    ]
}

fn runners() -> Runners {
    let m: Arc<dyn LlmClient> = Arc::new(FakeLlm::with_rules("test", rules()));
    Runners {
        llm: Some(Arc::new(LlmApiRunner::new(m.clone()))),
        agent: None,
        judge: Some(Arc::new(Judge::new(m.clone()))),
        router: Some(m),
    }
}

/// SQLite in memory by default. With `SKILLSARENA_TEST_DATABASE_URL`
/// (a Postgres server URL) each test gets its own fresh Postgres database.
async fn test_db() -> String {
    let Ok(base) = std::env::var("SKILLSARENA_TEST_DATABASE_URL") else {
        return "sqlite::memory:".into();
    };
    sqlx::any::install_default_drivers();
    let name = format!("sa_test_{}", uuid_like());
    let admin = sqlx::AnyPool::connect(&base).await.unwrap();
    // `name` is generated above from a timestamp and the pid (hex only).
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin)
        .await
        .unwrap();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    format!("{prefix}/{name}")
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{n:x}{:x}", std::process::id())
}

async fn state(env: &[(&str, &str)]) -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let url = test_db().await;
    let mut map: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    map.insert("DATA_DIR".into(), dir.path().display().to_string());
    map.insert("DATABASE_URL".into(), url.clone());
    let cfg = Config::from_source(&Source::from_parts(None, map).unwrap()).unwrap();
    let pool = skillsarena_server::db::connect(&url).await.unwrap();
    let st = build_with_pool(cfg, pool, Some(runners())).await.unwrap();
    skillsarena_server::jobs::start(st.clone()).await.unwrap();
    (st, dir)
}

fn connected_env(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![("AUTH_MODE", "connected"), ("PUBLIC_URL", ORIGIN)];
    v.extend_from_slice(extra);
    v
}

fn app(st: &AppState) -> Router {
    skillsarena_server::app(st.clone())
        .layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 5555))))
}

#[derive(Clone, Default)]
struct Auth {
    cookie: Option<String>,
    bearer: Option<String>,
    origin: Option<String>,
}

impl Auth {
    fn cookie(c: &str) -> Self {
        Self {
            cookie: Some(c.into()),
            origin: Some(ORIGIN.into()),
            bearer: None,
        }
    }
    fn bearer(t: &str) -> Self {
        Self {
            bearer: Some(t.into()),
            ..Default::default()
        }
    }
}

async fn call(
    app: &Router,
    method: Method,
    path: &str,
    auth: &Auth,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut b = Request::builder().method(method).uri(path);
    if let Some(c) = &auth.cookie {
        b = b.header(header::COOKIE, c);
    }
    if let Some(t) = &auth.bearer {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if let Some(o) = &auth.origin {
        b = b.header(header::ORIGIN, o);
    }
    let req = match body {
        Some(v) => b
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes)
        .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
    (status, headers, v)
}

async fn wait_run(app: &Router, auth: &Auth, id: &str) -> Value {
    for _ in 0..200 {
        let (s, _, v) = call(app, Method::GET, &format!("/v1/runs/{id}"), auth, None).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        if v["status"] == "done" || v["status"] == "error" {
            return v;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("run {id} never finished");
}

/// A signed-in user with a session cookie, without going through an IdP.
async fn user(st: &AppState, email: &str) -> (String, Auth) {
    let id = skillsarena_server::auth::provision(
        st,
        &skillsarena_server::auth::Identity {
            provider: "oidc",
            issuer: "https://idp.test".into(),
            subject: email.into(),
            email: Some(email.into()),
            name: None,
            preferred_username: None,
        },
    )
    .await
    .unwrap();
    let set = skillsarena_server::auth::start_session(st, &id)
        .await
        .unwrap();
    let cookie = set.split(';').next().unwrap().to_string();
    (id, Auth::cookie(&cookie))
}

fn skill(name: &str, body: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: Turns email signatures and vCards into the CRM contact-card JSON. Use when the user asks for a contact card.\n---\n\n{body}\n"
    )
}

// ---------------------------------------------------------------------------

#[tokio::test]
async fn solo_mode_plays_without_login() {
    let (st, _d) = state(&[]).await;
    let app = app(&st);
    let none = Auth::default();
    let (s, _, inst) = call(&app, Method::GET, "/v1/instance", &none, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(inst["auth_mode"], "solo");
    assert_eq!(inst["signed_in"], true);

    let (s, _, v) = call(&app, Method::POST, "/v1/runs", &none, Some(json!({"challenge_id": "core/contact-card", "skill_md": skill("contact-card", "Reply with JSON only.")}))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let run = wait_run(&app, &none, v["run_id"].as_str().unwrap()).await;
    assert_eq!(run["outcome"], "scored", "{run}");
    assert!(run["points"].as_i64().unwrap() > 600, "{run}");
    // Hidden task: status only, no details.
    let hidden = run["report"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["task_id"] == "card-from-file")
        .unwrap();
    assert_eq!(hidden["hidden"], true);
    assert_eq!(hidden["graders"], json!([]));
}

#[tokio::test]
async fn better_skills_score_higher_and_results_are_cached() {
    let (st, _d) = state(&[]).await;
    let app = app(&st);
    let a = Auth::default();
    let submit = |md: String| {
        let app = app.clone();
        let a = a.clone();
        async move {
            let (_, _, v) = call(
                &app,
                Method::POST,
                "/v1/runs",
                &a,
                Some(json!({"challenge_id": "core/contact-card", "skill_md": md})),
            )
            .await;
            wait_run(&app, &a, v["run_id"].as_str().unwrap()).await
        }
    };
    let weak = submit(skill("contact-card", "Make a card.")).await;
    let strong = submit(skill("contact-card", "Reply with JSON only.")).await;
    assert!(strong["points"].as_i64() > weak["points"].as_i64());

    let tokens_before: i64 =
        sqlx::query_scalar("SELECT tokens FROM token_usage WHERE user_id = '*'")
            .fetch_one(&st.db)
            .await
            .unwrap();
    let again = submit(skill("contact-card", "Reply with JSON only.")).await;
    assert_eq!(again["points"], strong["points"]);
    let tokens_after: i64 =
        sqlx::query_scalar("SELECT tokens FROM token_usage WHERE user_id = '*'")
            .fetch_one(&st.db)
            .await
            .unwrap();
    assert_eq!(
        tokens_before, tokens_after,
        "an identical run must come from the cache"
    );
}

#[tokio::test]
async fn connected_mode_requires_sign_in_and_blocks_cross_site_writes() {
    let (st, _d) = state(&connected_env(&[])).await;
    let app = app(&st);
    let (s, _, _) = call(&app, Method::GET, "/v1/me", &Auth::default(), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (_, alice) = user(&st, "alice@acme.com").await;
    let (s, _, me) = call(&app, Method::GET, "/v1/me", &alice, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["handle"], "alice");
    // First user with no admin list becomes admin.
    assert_eq!(me["role"], "admin");

    let mut evil = alice.clone();
    evil.origin = Some("https://evil.example".into());
    let (s, _, v) = call(
        &app,
        Method::POST,
        "/v1/runs",
        &evil,
        Some(json!({"challenge_id": "core/contact-card", "skill_md": "x"})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    assert_eq!(v["code"], "csrf");
}

#[tokio::test]
async fn device_login_gives_the_cli_a_key() {
    let (st, _d) = state(&connected_env(&[])).await;
    let app = app(&st);
    let anon = Auth::default();
    let (s, _, start) = call(
        &app,
        Method::POST,
        "/v1/auth/device/start",
        &anon,
        Some(json!({"client": "skillsarena"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{start}");
    assert_eq!(start["verification_uri"], format!("{ORIGIN}/device"));
    let dc = start["device_code"].as_str().unwrap().to_string();
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/auth/device/poll",
        &anon,
        Some(json!({"device_code": dc})),
    )
    .await;
    assert_eq!(s, StatusCode::PRECONDITION_REQUIRED);

    let (_, bob) = user(&st, "bob@acme.com").await;
    let code = start["user_code"].as_str().unwrap().to_lowercase(); // typed sloppily
    let (s, _, pending) = call(
        &app,
        Method::GET,
        &format!("/v1/auth/device/pending?user_code={code}"),
        &bob,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{pending}");
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/auth/device/approve",
        &bob,
        Some(json!({"user_code": code, "approve": true})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    tokio::time::sleep(std::time::Duration::from_secs(5)).await; // respect the poll interval
    let (s, _, granted) = call(
        &app,
        Method::POST,
        "/v1/auth/device/poll",
        &anon,
        Some(json!({"device_code": dc})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{granted}");
    let token = granted["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("sak_"));
    // A second poll can't mint another key.
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/auth/device/poll",
        &anon,
        Some(json!({"device_code": dc})),
    )
    .await;
    assert_eq!(s, StatusCode::GONE);

    let key = Auth::bearer(&token);
    let (s, _, sess) = call(&app, Method::GET, "/v1/auth/session", &key, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(sess["handle"], "bob");
    assert_eq!(sess["email"], "bob@acme.com");
    assert_eq!(sess["principal"], "api_key");
    // Bearer requests are exempt from the origin check (browsers don't send them).
    let (s, _, _) = call(&app, Method::POST, "/v1/auth/logout", &key, Some(json!({}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = call(&app, Method::GET, "/v1/auth/session", &key, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn email_domain_allowlist() {
    let (st, _d) = state(&connected_env(&[("ALLOWED_EMAIL_DOMAINS", "acme.com")])).await;
    let r = skillsarena_server::auth::provision(
        &st,
        &skillsarena_server::auth::Identity {
            provider: "oidc",
            issuer: "i".into(),
            subject: "s".into(),
            email: Some("eve@other.com".into()),
            name: None,
            preferred_username: None,
        },
    )
    .await;
    assert_eq!(r.unwrap_err().status, StatusCode::FORBIDDEN);
}

// --- OIDC against a fake identity provider ----------------------------------

#[derive(Clone, Default)]
struct Idp {
    nonce: Arc<Mutex<String>>,
    email: Arc<Mutex<String>>,
    verified: Arc<Mutex<bool>>,
    base: Arc<Mutex<String>>,
}

async fn spawn_idp() -> Idp {
    let idp = Idp::default();
    *idp.verified.lock().unwrap() = true;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    *idp.base.lock().unwrap() = base.clone();
    let n = include_str!("fixtures/test-idp-key.n").trim().to_string();
    let i2 = idp.clone();
    let router = Router::new()
        .route(
            "/.well-known/openid-configuration",
            get({
                let base = base.clone();
                move || async move { Json(json!({"issuer": base, "authorization_endpoint": format!("{base}/authorize"), "token_endpoint": format!("{base}/token"), "jwks_uri": format!("{base}/jwks")})) }
            }),
        )
        .route("/jwks", get(move || async move { Json(json!({"keys": [{"kty": "RSA", "kid": "k1", "alg": "RS256", "use": "sig", "n": n, "e": "AQAB"}]})) }))
        .route(
            "/token",
            post(move || {
                let i = i2.clone();
                async move {
                    let base = i.base.lock().unwrap().clone();
                    let now = chrono::Utc::now().timestamp();
                    let claims = json!({"iss": base, "aud": "arena-client", "sub": "idp-user-42", "email": i.email.lock().unwrap().clone(),
                        "email_verified": *i.verified.lock().unwrap(), "nonce": i.nonce.lock().unwrap().clone(), "iat": now, "exp": now + 300, "name": "Carol Example"});
                    let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
                    h.kid = Some("k1".into());
                    let key = jsonwebtoken::EncodingKey::from_rsa_pem(include_bytes!("fixtures/test-idp-key.pem")).unwrap();
                    Json(json!({"id_token": jsonwebtoken::encode(&h, &claims, &key).unwrap(), "token_type": "Bearer"}))
                }
            }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    idp
}

async fn oidc_login(app: &Router, idp: &Idp, email: &str) -> (StatusCode, HeaderMap) {
    *idp.email.lock().unwrap() = email.into();
    let (s, h, _) = call(
        app,
        Method::GET,
        "/v1/auth/oidc/start?next=/skills",
        &Auth::default(),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::SEE_OTHER);
    let loc = url::Url::parse(h[header::LOCATION].to_str().unwrap()).unwrap();
    let q: BTreeMap<String, String> = loc.query_pairs().into_owned().collect();
    assert_eq!(q["code_challenge_method"], "S256");
    *idp.nonce.lock().unwrap() = q["nonce"].clone();
    let (s, h, _) = call(
        app,
        Method::GET,
        &format!("/v1/auth/oidc/callback?code=abc&state={}", q["state"]),
        &Auth::default(),
        None,
    )
    .await;
    (s, h)
}

#[tokio::test]
async fn oidc_sign_in_creates_an_account() {
    let idp = spawn_idp().await;
    let issuer: &'static str = Box::leak(idp.base.lock().unwrap().clone().into_boxed_str());
    let (st, _d) = state(&connected_env(&[
        ("AUTH_PROVIDERS", "oidc"),
        ("OIDC_ISSUER", issuer),
        ("OIDC_CLIENT_ID", "arena-client"),
        ("OIDC_CLIENT_SECRET", "s3cret"),
        ("ADMIN_EMAILS", "boss@acme.com"),
    ]))
    .await;
    let app = app(&st);
    let (s, h) = oidc_login(&app, &idp, "Carol.Example@ACME.com").await;
    assert_eq!(s, StatusCode::SEE_OTHER, "{h:?}");
    assert_eq!(h[header::LOCATION], "/skills");
    let cookie = h[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert!(
        cookie.starts_with("__Host-skillsarena_session="),
        "https public URL → __Host- cookie"
    );
    let (_, _, me) = call(&app, Method::GET, "/v1/me", &Auth::cookie(&cookie), None).await;
    assert_eq!(me["handle"], "carol-example");
    assert_eq!(me["email"], "carol.example@acme.com");
    assert_eq!(
        me["role"], "member",
        "admins come from ADMIN_EMAILS when it's set"
    );

    // Same IdP subject again: same account, no duplicate.
    let (s, _) = oidc_login(&app, &idp, "carol.example@acme.com").await;
    assert_eq!(s, StatusCode::SEE_OTHER);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&st.db)
        .await
        .unwrap();
    assert_eq!(n, 1);

    // A replayed state is refused.
    let (_, h, _) = call(
        &app,
        Method::GET,
        "/v1/auth/oidc/callback?code=abc&state=st_replayed",
        &Auth::default(),
        None,
    )
    .await;
    assert!(
        h[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/login?error=")
    );

    // Explicitly unverified email is refused.
    *idp.verified.lock().unwrap() = false;
    let (_, h) = oidc_login(&app, &idp, "dave@acme.com").await;
    assert!(
        h[header::LOCATION].to_str().unwrap().contains("verified"),
        "{h:?}"
    );
}

// --- AgentSkillsPro sign-in against a fake API ------------------------------

#[derive(Clone, Default)]
struct FakeAsp {
    polls: Arc<Mutex<u32>>,
    revoked: Arc<Mutex<Vec<String>>>,
}

async fn spawn_asp() -> (String, FakeAsp) {
    let f = FakeAsp::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (f1, f2) = (f.clone(), f.clone());
    let router = Router::new()
        .route("/v1/auth/device/start", post(|| async { Json(json!({"device_code": "dc_1", "user_code": "ABCD-EFGH", "verification_uri": "https://console.agentskillspro.com/device", "interval": 1, "expires_in": 600})) }))
        .route(
            "/v1/auth/device/poll",
            post(move || {
                let f = f1.clone();
                async move {
                    let mut p = f.polls.lock().unwrap();
                    *p += 1;
                    if *p == 1 {
                        (StatusCode::PRECONDITION_REQUIRED, Json(json!({"status": "authorization_pending"})))
                    } else {
                        (StatusCode::OK, Json(json!({"status": "granted", "token": "aspk_test", "token_type": "bearer", "workspace_id": "ws_acme"})))
                    }
                }
            }),
        )
        .route("/v1/auth/session", get(|| async { Json(json!({"workspace_id": "ws_acme", "session_id": "key_9", "principal": "api_key", "user_id": "usr_asp_7", "email": "erin@acme.com"})) }))
        .route(
            "/v1/auth/keys/:id",
            delete(move |axum::extract::Path(id): axum::extract::Path<String>| {
                let f = f2.clone();
                async move {
                    f.revoked.lock().unwrap().push(id);
                    Json(json!({}))
                }
            }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (base, f)
}

#[tokio::test]
async fn agentskillspro_sign_in_never_keeps_the_key() {
    let (asp, fake) = spawn_asp().await;
    let asp: &'static str = Box::leak(asp.into_boxed_str());
    let (st, _d) = state(&connected_env(&[
        ("AUTH_PROVIDERS", "agentskillspro"),
        ("ASP_URL", asp),
        ("ASP_ALLOWED_WORKSPACES", "ws_acme"),
    ]))
    .await;
    let app = app(&st);
    let anon = Auth {
        origin: Some(ORIGIN.into()),
        ..Default::default()
    };
    let (s, h, start) = call(
        &app,
        Method::POST,
        "/v1/auth/asp/start",
        &anon,
        Some(json!({})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{start}");
    assert_eq!(start["user_code"], "ABCD-EFGH");
    let browser = h[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let login = json!({"login_id": start["login_id"]});

    // Without the browser cookie that started it, the login id is useless.
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/auth/asp/poll",
        &anon,
        Some(login.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::GONE);

    let me = Auth::cookie(&browser);
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/auth/asp/poll",
        &me,
        Some(login.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::PRECONDITION_REQUIRED);
    let (s, h, v) = call(&app, Method::POST, "/v1/auth/asp/poll", &me, Some(login)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        fake.revoked.lock().unwrap().as_slice(),
        ["key_9"],
        "the AgentSkillsPro key is revoked at once"
    );
    let session = h
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap())
        .find(|c| c.starts_with("__Host-skillsarena_session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let (_, _, who) = call(&app, Method::GET, "/v1/me", &Auth::cookie(&session), None).await;
    assert_eq!(who["handle"], "erin");
    assert_eq!(who["email"], "erin@acme.com");
}

// --- Publishing and Showdown -------------------------------------------------

async fn publish(app: &Router, who: &Auth, md: &str, extra: Value) -> (StatusCode, Value) {
    let mut body = json!({"skill_md": md});
    if let Value::Object(m) = extra {
        for (k, v) in m {
            body[k] = v;
        }
    }
    let (s, _, v) = call(app, Method::POST, "/v1/skills", who, Some(body)).await;
    (s, v)
}

#[tokio::test]
async fn publishing_rules() {
    let (st, _d) = state(&connected_env(&[("ADMIN_EMAILS", "root@acme.com")])).await;
    let app = app(&st);
    let (_, alice) = user(&st, "alice@acme.com").await;
    let (_, bob) = user(&st, "bob@acme.com").await;

    let (s, v) = publish(&app, &alice, "not a skill", json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = publish(
        &app,
        &alice,
        &skill("card-maker", "Reply with JSON only."),
        json!({}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ref"], "@alice/card-maker");
    assert_eq!(v["version"], "1.0.0");
    let (_, v) = publish(
        &app,
        &alice,
        &skill("card-maker", "Reply with JSON only. v2"),
        json!({}),
    )
    .await;
    assert_eq!(v["version"], "1.0.1");
    let (s, _) = publish(
        &app,
        &alice,
        &skill("card-maker", "again"),
        json!({"version": "1.0.1"}),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "versions are immutable");

    // Handles lock after the first publish.
    let (s, _, _) = call(
        &app,
        Method::PATCH,
        "/v1/me",
        &alice,
        Some(json!({"handle": "alicia"})),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);

    // Secrets don't get published.
    let (s, v) = publish(
        &app,
        &alice,
        &skill("leaky", "x"),
        json!({"files": {".env": "S0VZPTE="}}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["error"].as_str().unwrap().contains("secret"), "{v}");

    // Private skills are invisible to colleagues.
    publish(
        &app,
        &alice,
        &skill("secret-sauce", "x"),
        json!({"visibility": "private"}),
    )
    .await;
    let (s, _, _) = call(
        &app,
        Method::GET,
        "/v1/skills/alice/secret-sauce",
        &bob,
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, _, list) = call(&app, Method::GET, "/v1/skills", &bob, None).await;
    let refs: Vec<&str> = list["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["ref"].as_str().unwrap())
        .collect();
    assert!(
        refs.contains(&"@alice/card-maker") && !refs.contains(&"@alice/secret-sauce"),
        "{refs:?}"
    );

    // Only the owner yanks.
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/skills/alice/card-maker/versions/1.0.0/yank",
        &bob,
        Some(json!({})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/skills/alice/card-maker/versions/1.0.0/yank",
        &alice,
        Some(json!({})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Bundles download intact.
    let req = Request::builder()
        .uri("/v1/skills/@alice/card-maker/versions/latest/bundle")
        .header(header::COOKIE, bob.cookie.clone().unwrap())
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let sha = resp.headers()["x-skillsarena-sha256"]
        .to_str()
        .unwrap()
        .to_string();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(skillsarena_core::sha256_hex(&bytes), sha);
    assert!(
        skillsarena_core::bundle::unpack(&bytes, false)
            .unwrap()
            .skill_md
            .contains("v2")
    );
}

#[tokio::test]
async fn showdown_ranks_published_skills() {
    let (st, _d) = state(&connected_env(&[])).await;
    let app = app(&st);
    let (_, alice) = user(&st, "alice@acme.com").await;
    let (_, bob) = user(&st, "bob@acme.com").await;
    // Named after the challenge, so both enter the core.contact-card suite.
    let (_, a) = publish(
        &app,
        &alice,
        &skill("contact-card", "Reply with JSON only."),
        json!({}),
    )
    .await;
    assert_eq!(a["showdown"][0]["suite"], "core.contact-card", "{a}");
    let (_, b) = publish(
        &app,
        &bob,
        &skill("contact-card", "Make a nice card."),
        json!({}),
    )
    .await;
    assert_eq!(b["showdown"][0]["suite"], "core.contact-card", "{b}");

    let mut board = json!(null);
    for _ in 0..200 {
        let (_, _, v) = call(
            &app,
            Method::GET,
            "/v1/showdown/core.contact-card",
            &alice,
            None,
        )
        .await;
        if v["leaderboard"]
            .as_array()
            .is_some_and(|l| l.len() == 2 && l.iter().all(|e| e["status"] == "scored"))
            && !v["matches"].as_array().unwrap().is_empty()
        {
            board = v;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(!board.is_null(), "showdown never finished");
    assert_eq!(
        board["leaderboard"][0]["ref"], "@alice/contact-card",
        "{board}"
    );
    assert!(
        board["leaderboard"][0]["rating"].as_i64() > board["leaderboard"][1]["rating"].as_i64()
    );
    assert_eq!(board["matches"].as_array().unwrap().len(), 1);
}

// --- Modes -----------------------------------------------------------------------

#[tokio::test]
async fn daily_is_stable_and_limited() {
    let (st, _d) = state(&[("DAILY_ATTEMPTS", "1")]).await;
    let app = app(&st);
    let a = Auth::default();
    let (_, _, d1) = call(&app, Method::GET, "/v1/daily", &a, None).await;
    let (_, _, d2) = call(&app, Method::GET, "/v1/daily", &a, None).await;
    assert_eq!(d1["challenge"]["id"], d2["challenge"]["id"]);
    let (s, _, v) = call(
        &app,
        Method::POST,
        "/v1/daily/submit",
        &a,
        Some(json!({"skill_md": skill("x-skill", "x")})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    wait_run(&app, &a, v["run_id"].as_str().unwrap()).await;
    let (s, _, _) = call(
        &app,
        Method::POST,
        "/v1/daily/submit",
        &a,
        Some(json!({"skill_md": skill("x-skill", "y")})),
    )
    .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn ladder_moves_ratings() {
    let (st, _d) = state(&[]).await;
    let app = app(&st);
    let a = Auth::default();
    let (_, _, l) = call(&app, Method::GET, "/v1/ladder", &a, None).await;
    assert_eq!(l["rating"], 1200);
    assert!(l["next"]["id"].is_string());
    let (_, _, v) = call(&app, Method::POST, "/v1/ladder/submit", &a, Some(json!({"challenge_id": "core/contact-card", "skill_md": skill("contact-card", "Reply with JSON only.")}))).await;
    let run = wait_run(&app, &a, v["run_id"].as_str().unwrap()).await;
    assert_eq!(run["outcome"], "scored");
    let (_, _, l) = call(&app, Method::GET, "/v1/ladder", &a, None).await;
    assert_ne!(l["rating"], 1200, "{l}");
    assert_eq!(l["games"], 1);
    let (_, _, board) = call(&app, Method::GET, "/v1/leaderboards/ladder", &a, None).await;
    assert_eq!(board["leaderboard"][0]["handle"], "local");
}

#[tokio::test]
async fn coach_tracks_competencies_and_hints() {
    let (st, _d) = state(&[]).await;
    let app = app(&st);
    let a = Auth::default();
    let (s, _, next) = call(&app, Method::POST, "/v1/coach/next", &a, Some(json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{next}");
    let (_, _, hint) = call(&app, Method::POST, "/v1/coach/hint", &a, Some(json!({}))).await;
    assert!(!hint["hints"].as_array().unwrap().is_empty());
    let (_, _, v) = call(
        &app,
        Method::POST,
        "/v1/coach/submit",
        &a,
        Some(json!({"skill_md": skill("anything", "Do it.")})),
    )
    .await;
    wait_run(&app, &a, v["run_id"].as_str().unwrap()).await;
    let (_, _, coach) = call(&app, Method::GET, "/v1/coach", &a, None).await;
    assert!(
        !coach["competencies"].as_array().unwrap().is_empty(),
        "{coach}"
    );
    assert_eq!(coach["session"]["attempts"], 1);
}

#[tokio::test]
async fn no_model_means_a_clear_503_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let mut map = BTreeMap::new();
    map.insert("DATA_DIR".to_string(), dir.path().display().to_string());
    let cfg = Config::from_source(&Source::from_parts(None, map).unwrap()).unwrap();
    let pool = skillsarena_server::db::connect("sqlite::memory:")
        .await
        .unwrap();
    let st = build_with_pool(cfg, pool, Some(Runners::default()))
        .await
        .unwrap();
    let app = app(&st);
    let (s, _, v) = call(
        &app,
        Method::POST,
        "/v1/runs",
        &Auth::default(),
        Some(json!({"challenge_id": "core/contact-card", "skill_md": "x"})),
    )
    .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        v["error"].as_str().unwrap().contains("SKILLSARENA_LLM"),
        "{v}"
    );
    let (_, _, inst) = call(&app, Method::GET, "/v1/instance", &Auth::default(), None).await;
    assert_eq!(inst["ready"], false);
}

#[tokio::test]
async fn capabilities_and_health() {
    let (st, _d) = state(&connected_env(&[])).await;
    let app = app(&st);
    let (s, _, caps) = call(
        &app,
        Method::GET,
        "/v1/capabilities",
        &Auth::default(),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(caps["core"], "skillsarena");
    assert!(
        caps["capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("device_login"))
    );
    let (s, _, _) = call(&app, Method::GET, "/readyz", &Auth::default(), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, h, _) = call(&app, Method::GET, "/healthz", &Auth::default(), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h["x-content-type-options"], "nosniff");
}

// --- Head-to-head over a real WebSocket ------------------------------------------

#[tokio::test]
async fn live_match_between_two_players() {
    use futures::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin: &'static str = Box::leak(format!("http://127.0.0.1:{port}").into_boxed_str());
    let (st, _d) = state(&[
        ("AUTH_MODE", "connected"),
        ("PUBLIC_URL", origin),
        ("LIVE_MINUTES", "1"),
    ])
    .await;
    skillsarena_server::live::spawn(st.clone());
    let service =
        skillsarena_server::app(st.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let (_, alice) = user(&st, "alice@acme.com").await;
    let (_, bob) = user(&st, "bob@acme.com").await;
    let connect = |cookie: String| async move {
        let mut req = format!("ws://127.0.0.1:{port}/v1/live/ws")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("cookie", cookie.parse().unwrap());
        req.headers_mut().insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(req).await.unwrap().0
    };
    // A cross-site page can't open the socket.
    let mut bad = format!("ws://127.0.0.1:{port}/v1/live/ws")
        .into_client_request()
        .unwrap();
    bad.headers_mut()
        .insert("cookie", alice.cookie.clone().unwrap().parse().unwrap());
    bad.headers_mut()
        .insert("origin", "https://evil.example".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(bad).await.is_err());

    let mut a = connect(alice.cookie.clone().unwrap()).await;
    let mut b = connect(bob.cookie.clone().unwrap()).await;
    async fn next_of(
        ws: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
        kind: &str,
    ) -> Value {
        loop {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(15), ws.next())
                .await
                .expect("timed out")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = msg {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == kind {
                    return v;
                }
                assert_ne!(v["type"], "error", "{v}");
            }
        }
    }
    next_of(&mut a, "hello").await;
    next_of(&mut b, "hello").await;
    a.send(Message::Text(json!({"type": "join_queue"}).to_string()))
        .await
        .unwrap();
    b.send(Message::Text(json!({"type": "join_queue"}).to_string()))
        .await
        .unwrap();
    let ma = next_of(&mut a, "match_found").await;
    let mb = next_of(&mut b, "match_found").await;
    assert_eq!(ma["match_id"], mb["match_id"]);
    assert_eq!(ma["opponent"]["handle"], "bob");
    assert!(ma["challenge"]["tasks"].as_array().is_some());

    // Alice submits, Bob doesn't: Alice can't lose.
    let md = skill("contact-card", "Reply with JSON only.");
    a.send(Message::Text(
        json!({"type": "submit", "skill_md": md}).to_string(),
    ))
    .await
    .unwrap();
    next_of(&mut a, "run_started").await;
    next_of(&mut a, "run_result").await;
    next_of(&mut b, "opponent_progress").await;
    a.send(Message::Text(json!({"type": "lock_in"}).to_string()))
        .await
        .unwrap();
    b.send(Message::Text(json!({"type": "lock_in"}).to_string()))
        .await
        .unwrap();
    let ea = next_of(&mut a, "match_ended").await;
    let eb = next_of(&mut b, "match_ended").await;
    assert_eq!(ea["rated"], true);
    assert_ne!(ea["result"], "lost", "{ea}");
    assert_eq!(
        eb["result"],
        if ea["result"] == "won" {
            "lost"
        } else {
            "draw"
        }
    );
    let (_, _, board) = call(&app(&st), Method::GET, "/v1/live", &alice, None).await;
    assert_eq!(board["recent"].as_array().unwrap().len(), 1, "{board}");
}
