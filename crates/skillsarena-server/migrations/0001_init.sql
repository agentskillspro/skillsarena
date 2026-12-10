-- skillsarena schema. Portable across SQLite and Postgres: TEXT ids (prefixed
-- uuids), TEXT timestamps (RFC 3339 UTC, millisecond precision, so they sort),
-- BIGINT and DOUBLE PRECISION numbers, INTEGER 0/1 booleans, JSON as TEXT.

-- Accounts -----------------------------------------------------------------

CREATE TABLE users (
    id TEXT PRIMARY KEY,
    handle TEXT NOT NULL UNIQUE,
    email TEXT UNIQUE,
    display_name TEXT,
    role TEXT NOT NULL DEFAULT 'member',            -- admin | member
    disabled INTEGER NOT NULL DEFAULT 0,
    handle_locked INTEGER NOT NULL DEFAULT 0,       -- set on first publish: handles are part of skill names
    created_at TEXT NOT NULL,
    last_seen_at TEXT
);

-- Who a user is at an identity provider. Keyed on (provider, issuer, subject),
-- never on email: emails get reassigned, subjects don't.
CREATE TABLE identities (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,                         -- oidc | agentskillspro | solo
    issuer TEXT NOT NULL,
    subject TEXT NOT NULL,
    email TEXT,
    created_at TEXT NOT NULL,
    UNIQUE (provider, issuer, subject)
);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    last_used_at TEXT
);

CREATE TABLE api_keys (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_used_at TEXT,
    revoked_at TEXT
);

-- CLI login (`skillsarena login`), the same protocol as AgentSkillsPro's.
CREATE TABLE device_codes (
    device_code_hash TEXT PRIMARY KEY,
    user_code TEXT NOT NULL UNIQUE,
    client TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',         -- pending | approved | denied | consumed
    user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    api_key_id TEXT,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    last_poll_at TEXT
);

-- An OIDC login in flight: single use, short-lived.
CREATE TABLE oidc_logins (
    state TEXT PRIMARY KEY,
    nonce_hash TEXT NOT NULL,
    pkce_verifier TEXT NOT NULL,
    redirect_to TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- An AgentSkillsPro sign-in in flight, bound to the browser that started it.
CREATE TABLE asp_logins (
    id TEXT PRIMARY KEY,
    browser_hash TEXT NOT NULL,
    device_code TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE TABLE audit_log (
    id TEXT PRIMARY KEY,
    at TEXT NOT NULL,
    user_id TEXT,
    action TEXT NOT NULL,
    target TEXT,
    detail TEXT
);
CREATE INDEX audit_log_at ON audit_log (at);

CREATE TABLE instance_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Content --------------------------------------------------------------------

-- Challenges live in packs on disk (and in the binary); this table mirrors
-- what's loaded so runs and leaderboards can join on it.
CREATE TABLE challenges (
    id TEXT PRIMARY KEY,                            -- <pack>/<id>
    pack TEXT NOT NULL,
    version BIGINT NOT NULL,
    content_hash TEXT NOT NULL,
    title TEXT NOT NULL,
    difficulty BIGINT NOT NULL,
    competencies TEXT NOT NULL,                     -- JSON array
    modes TEXT NOT NULL,                            -- JSON array
    needs_agent INTEGER NOT NULL DEFAULT 0,
    active INTEGER NOT NULL DEFAULT 1,
    loaded_at TEXT NOT NULL
);

CREATE TABLE skills (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    visibility TEXT NOT NULL DEFAULT 'internal',   -- internal | private
    latest_version TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (owner_id, name)
);

CREATE TABLE skill_versions (
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    version TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    size BIGINT NOT NULL,
    storage_key TEXT NOT NULL,
    skill_md TEXT NOT NULL,
    file_list TEXT NOT NULL DEFAULT '[]',           -- JSON array of other files
    skill_tokens BIGINT NOT NULL,
    quality BIGINT NOT NULL,
    lint_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    yanked_at TEXT,
    UNIQUE (skill_id, version)
);

-- Runs -------------------------------------------------------------------------

CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,                             -- practice | daily | ladder | coach | live | showdown
    user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    challenge_id TEXT NOT NULL,
    challenge_hash TEXT NOT NULL,
    skill_version_id TEXT,
    skill_sha256 TEXT NOT NULL,
    skill_md TEXT NOT NULL,
    context TEXT,                                   -- daily date, coach session, live match, showdown suite
    samples BIGINT NOT NULL DEFAULT 1,
    status TEXT NOT NULL DEFAULT 'queued',          -- queued | running | done | error
    outcome TEXT,                                   -- scored | rejected | void
    points BIGINT,
    runner_profile TEXT,
    report_json TEXT,
    tokens_in BIGINT NOT NULL DEFAULT 0,
    tokens_out BIGINT NOT NULL DEFAULT 0,
    error TEXT,
    created_at TEXT NOT NULL,
    started_at TEXT,
    finished_at TEXT
);
CREATE INDEX runs_user ON runs (user_id, created_at);
CREATE INDEX runs_status ON runs (status, created_at);
CREATE INDEX runs_challenge ON runs (challenge_id, kind, points);
CREATE INDEX runs_context ON runs (kind, context);

-- Identical skill + challenge + runner + samples → identical report.
CREATE TABLE result_cache (
    key TEXT PRIMARY KEY,
    report_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE token_usage (
    day TEXT NOT NULL,
    user_id TEXT NOT NULL,                          -- '*' for the instance total
    tokens BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (day, user_id)
);

-- Modes ------------------------------------------------------------------------

CREATE TABLE daily_challenges (
    day TEXT PRIMARY KEY,
    challenge_id TEXT NOT NULL
);

-- Elo ratings for players (per mode) and skills (per Showdown suite).
CREATE TABLE ratings (
    subject_type TEXT NOT NULL,                     -- user | skill
    subject_id TEXT NOT NULL,
    arena TEXT NOT NULL,                            -- ladder | live | showdown:<suite>
    rating BIGINT NOT NULL,
    games BIGINT NOT NULL DEFAULT 0,
    wins BIGINT NOT NULL DEFAULT 0,
    losses BIGINT NOT NULL DEFAULT 0,
    draws BIGINT NOT NULL DEFAULT 0,
    peak BIGINT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (subject_type, subject_id, arena)
);
CREATE INDEX ratings_arena ON ratings (arena, rating);

CREATE TABLE rating_events (
    id TEXT PRIMARY KEY,
    subject_type TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    arena TEXT NOT NULL,
    source TEXT NOT NULL,                           -- a run or match id
    delta BIGINT NOT NULL,
    rating_after BIGINT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX rating_events_subject ON rating_events (subject_type, subject_id, arena, at);

CREATE TABLE player_competencies (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    competency TEXT NOT NULL,
    alpha DOUBLE PRECISION NOT NULL,
    beta DOUBLE PRECISION NOT NULL,
    attempts BIGINT NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, competency)
);

CREATE TABLE coach_sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    current_challenge TEXT,
    attempts BIGINT NOT NULL DEFAULT 0,
    hints_used BIGINT NOT NULL DEFAULT 0,
    xp BIGINT NOT NULL DEFAULT 0,
    started_at TEXT NOT NULL,
    ended_at TEXT
);

CREATE TABLE live_matches (
    id TEXT PRIMARY KEY,
    challenge_id TEXT NOT NULL,
    player_a TEXT NOT NULL,
    player_b TEXT,                                  -- null for a ghost match
    ghost_run TEXT,                                 -- the run a ghost replays
    status TEXT NOT NULL,                           -- active | done | abandoned
    best_a BIGINT,
    best_b BIGINT,
    winner TEXT,                                    -- a | b | draw
    started_at TEXT NOT NULL,
    ends_at TEXT NOT NULL,
    ended_at TEXT
);

-- Showdown: published skills compete on suites of challenges.
CREATE TABLE showdown_suites (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    challenge_ids TEXT NOT NULL,                    -- JSON array
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE showdown_entries (
    suite_id TEXT NOT NULL REFERENCES showdown_suites(id) ON DELETE CASCADE,
    skill_id TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    skill_version_id TEXT NOT NULL,
    status TEXT NOT NULL,                           -- pending | scored | void
    score DOUBLE PRECISION,                         -- mean points / 1000 over the suite
    updated_at TEXT NOT NULL,
    PRIMARY KEY (suite_id, skill_id)
);

CREATE TABLE showdown_matches (
    id TEXT PRIMARY KEY,
    suite_id TEXT NOT NULL,
    a_skill TEXT NOT NULL,
    b_skill TEXT NOT NULL,
    a_version TEXT NOT NULL,
    b_version TEXT NOT NULL,
    a_score DOUBLE PRECISION NOT NULL,
    b_score DOUBLE PRECISION NOT NULL,
    outcome TEXT NOT NULL,                          -- a | b | draw
    a_delta BIGINT NOT NULL,
    b_delta BIGINT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX showdown_matches_suite ON showdown_matches (suite_id, at);
