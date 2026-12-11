#!/usr/bin/env bash
# End-to-end test of skillsarena against a LOCAL AgentSkillsPro API
# (agentskillspro/api-agentskillspro-com, main) in dev mode, where magic
# sign-in links are printed to the API's log. Never point this at production.
#
# It exercises, with the real binaries:
#   1. the CLI and AgentSkillsPro: login --asp (device flow), whoami --asp,
#      publish --to agentskillspro (listing, presigned upload, confirm, and the
#      "already listed, upload again" path), ASP_API_KEY, logout --asp (the key
#      is revoked, not just forgotten);
#   2. a skillsarena server's "Sign in with AgentSkillsPro": the account is the
#      person who approved (email from /v1/auth/session) and the instance keeps
#      no AgentSkillsPro key;
#   3. the CLI and the skillsarena instance: login (device flow approved in the
#      browser session from 2), whoami, publish, install, logout.
#
# Setup (from a checkout of the API repo), then run this script:
#   docker run -d --rm --name asp-pg -e POSTGRES_USER=asp -e POSTGRES_PASSWORD=asp \
#     -e POSTGRES_DB=asp -p 127.0.0.1:55441:5432 postgres:16-alpine
#   docker run -d --rm --name asp-minio -e MINIO_ROOT_USER=minio -e MINIO_ROOT_PASSWORD=minio-secret \
#     -p 127.0.0.1:59170:9000 minio/minio server /data
#   docker exec asp-minio sh -c 'mc alias set l http://127.0.0.1:9000 minio minio-secret && mc mb l/asp'
#   ASP_ENV=dev ASP_DATABASE_URL=postgres://asp:asp@127.0.0.1:55441/asp \
#     ASP_API_BIND=127.0.0.1:47930 ASP_API_PUBLIC_URL=http://127.0.0.1:47930 \
#     ASP_CONSOLE_URL=http://console.local ASP_EMAIL_DRIVER=console \
#     HETZNER_S3_ENDPOINT=http://127.0.0.1:59170 HETZNER_S3_BUCKET=asp HETZNER_S3_KEY=minio \
#     HETZNER_S3_SECRET=minio-secret HETZNER_S3_REGION=us-east-1 HETZNER_S3_VHOST=false \
#     cargo run -p asp-api > /tmp/asp-api.log 2>&1 &
#   ASP=http://127.0.0.1:47930 API_LOG=/tmp/asp-api.log bash scripts/asp-e2e.sh
set -euo pipefail
ASP=${ASP:-http://127.0.0.1:47930}
API_LOG=${API_LOG:?set API_LOG to the API process log (the dev mailer prints sign-in links there)}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${SKILLSARENA_BIN:-$ROOT/target/debug/skillsarena}
W=$(mktemp -d)
PORT=${ARENA_PORT:-18660}
ARENA=http://127.0.0.1:$PORT
RUN=$(date +%s)
export SKILLSARENA_ASP_URL=$ASP SKILLSARENA_HOME=$W/home NO_COLOR=1
unset SKILLSARENA_URL SKILLSARENA_API_KEY ASP_API_KEY
step() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*"; exit 1; }
cleanup() { [ -n "${ARENA_PID:-}" ] && kill "$ARENA_PID" 2>/dev/null || true; }
trap cleanup EXIT

# Sign in to AgentSkillsPro "in the browser": request a magic link, read it
# from the API log, redeem it. Prints a console session token.
asp_session() {
  local email=$1 token
  curl -sf -X POST "$ASP/v1/auth/magic/request" -H 'content-type: application/json' -d "{\"email\":\"$email\"}" >/dev/null
  for _ in $(seq 1 40); do
    token=$(grep -A1 "sign-in link for $email" "$API_LOG" | sed -n 's/.*token=//p' | tail -1)
    [ -n "$token" ] && break
    sleep 0.25
  done
  [ -n "$token" ] || fail "no magic link for $email in $API_LOG"
  token=$(python3 -c 'import sys, urllib.parse; print(urllib.parse.unquote(sys.argv[1]))' "$token")
  curl -sf -X POST "$ASP/v1/auth/magic/redeem" -H 'content-type: application/json' -d "{\"token\":\"$token\"}" | python3 -c 'import sys, json; print(json.load(sys.stdin)["token"])'
}
asp_approve() { # session user_code
  curl -sf -X POST "$ASP/v1/auth/device/approve" -H "authorization: Bearer $1" -H 'content-type: application/json' -d "{\"user_code\":\"$2\"}" >/dev/null
}
saved_token() { # server
  python3 -c 'import sys, json; print(json.load(open(sys.argv[1]))["servers"][sys.argv[2]]["token"])' "$W/home/credentials.json" "$1"
}

ALICE=alice-$RUN@acme.test
ERIN=erin-$RUN@acme.test
SLUG=sa-e2e-$RUN

# A skill to publish.
mkdir -p "$W/skill/references"
cat > "$W/skill/SKILL.md" <<EOF
---
name: $SLUG
description: Extracts invoice numbers, currencies, totals and due dates from plain-text invoices into JSON. Use when the user shares an invoice and wants its numbers.
---

# Invoice fields

Return JSON only. See references/currencies.md.
EOF
echo "EUR GBP USD" > "$W/skill/references/currencies.md"

# --- 1. The CLI and AgentSkillsPro --------------------------------------------

step "whoami --asp before login (expect: not logged in)"
if $S whoami --asp; then fail "whoami --asp succeeded without a login"; fi

step "publish --to agentskillspro without an account (expect: says how to log in)"
if $S publish "$W/skill" --to agentskillspro 2> "$W/pub.err"; then fail "publish worked without login"; fi
grep -q "login --asp" "$W/pub.err" || fail "error doesn't say how to log in: $(cat "$W/pub.err")"
cat "$W/pub.err"

step "login --asp (device flow, approved by $ALICE)"
$S login --asp > "$W/login.out" 2>&1 &
LOGIN_PID=$!
for _ in $(seq 1 40); do grep -q "enter the code" "$W/login.out" && break; sleep 0.25; done
CODE=$(sed -n 's/.*enter the code *//p' "$W/login.out" | tr -d '[:space:]')
[ -n "$CODE" ] || fail "no device code printed: $(cat "$W/login.out")"
ALICE_SESSION=$(asp_session "$ALICE")
asp_approve "$ALICE_SESSION" "$CODE"
wait "$LOGIN_PID" || fail "login failed: $(cat "$W/login.out")"
cat "$W/login.out"
grep -q "logged in to $ASP" "$W/login.out" || fail "login didn't confirm"
[ "$(stat -c %a "$W/home/credentials.json")" = 600 ] || fail "credentials file isn't 0600"

step "whoami --asp names the approver"
$S whoami --asp | tee "$W/who.out"
grep -q "$ALICE" "$W/who.out" || fail "whoami --asp doesn't show $ALICE"

step "publish --to agentskillspro"
$S publish "$W/skill" --to agentskillspro --version 1.0.0 | tee "$W/pub.out"
grep -q "published $SLUG 1.0.0 to AgentSkillsPro" "$W/pub.out" || fail "publish didn't confirm"
curl -sf "$ASP/v1/skills/$SLUG" | tee "$W/listing.json" | python3 -c 'import sys, json; d = json.load(sys.stdin); assert d.get("slug", d.get("listing", {}).get("slug")) == sys.argv[1], d' "$SLUG" \
  || fail "the listing isn't readable on AgentSkillsPro: $(cat "$W/listing.json")"
echo "listing $SLUG is live"

step "publish again (already listed: the bundle is uploaded again, not an error)"
$S publish "$W/skill" --to agentskillspro --version 1.0.0 | tee "$W/pub2.out"
grep -q "published $SLUG" "$W/pub2.out" || fail "republish failed"

step "another account can't take the slug"
BOB_SESSION=$(asp_session "bob-$RUN@acme.test")
BOB_KEY=$(curl -sf -X POST "$ASP/v1/auth/keys" -H "authorization: Bearer $BOB_SESSION" -H 'content-type: application/json' -d '{"name":"e2e"}' | python3 -c 'import sys, json; print(json.load(sys.stdin)["secret"])')
if ASP_API_KEY=$BOB_KEY $S publish "$W/skill" --to agentskillspro 2> "$W/taken.err"; then fail "bob published over alice's slug"; fi
grep -q "already taken" "$W/taken.err" || fail "unclear error: $(cat "$W/taken.err")"
cat "$W/taken.err"

step "ASP_API_KEY works without a saved login"
ASP_API_KEY=$BOB_KEY SKILLSARENA_HOME=$W/empty $S whoami --asp | tee "$W/bob.out"
grep -q "bob-$RUN@acme.test" "$W/bob.out" || fail "ASP_API_KEY not used"

step "logout --asp revokes the key"
KEY=$(saved_token "$ASP")
$S logout --asp
code=$(curl -s -o /dev/null -w '%{http_code}' "$ASP/v1/auth/session" -H "authorization: Bearer $KEY")
[ "$code" = 401 ] || fail "the key still works after logout (HTTP $code)"
echo "key revoked (HTTP $code)"

# --- 2. A skillsarena server signs people in with AgentSkillsPro ---------------

step "start a connected skillsarena with AgentSkillsPro sign-in"
SKILLSARENA_AUTH_MODE=connected SKILLSARENA_PUBLIC_URL=$ARENA SKILLSARENA_AUTH_PROVIDERS=agentskillspro \
  SKILLSARENA_ADMIN_EMAILS=$ERIN SKILLSARENA_LLM=fake/demo \
  "$S" serve --port "$PORT" --data-dir "$W/arena" > "$W/arena.log" 2>&1 &
ARENA_PID=$!
for _ in $(seq 1 60); do curl -sf "$ARENA/healthz" >/dev/null && break; sleep 0.25; done
curl -sf "$ARENA/healthz" >/dev/null || fail "the arena didn't start: $(cat "$W/arena.log")"

step "Sign in with AgentSkillsPro (browser flow, approved by $ERIN)"
JAR=$W/jar
H=(-H "origin: $ARENA" -H 'content-type: application/json')
START=$(curl -sf -c "$JAR" -b "$JAR" -X POST "${H[@]}" "$ARENA/v1/auth/asp/start" -d '{}')
LOGIN_ID=$(echo "$START" | python3 -c 'import sys, json; print(json.load(sys.stdin)["login_id"])')
UCODE=$(echo "$START" | python3 -c 'import sys, json; print(json.load(sys.stdin)["user_code"])')
code=$(curl -s -o /dev/null -w '%{http_code}' -c "$JAR" -b "$JAR" -X POST "${H[@]}" "$ARENA/v1/auth/asp/poll" -d "{\"login_id\":\"$LOGIN_ID\"}")
[ "$code" = 428 ] || fail "expected 428 before approval, got $code"
ERIN_SESSION=$(asp_session "$ERIN")
asp_approve "$ERIN_SESSION" "$UCODE"
for _ in $(seq 1 20); do
  code=$(curl -s -o /dev/null -w '%{http_code}' -c "$JAR" -b "$JAR" -X POST "${H[@]}" "$ARENA/v1/auth/asp/poll" -d "{\"login_id\":\"$LOGIN_ID\"}")
  [ "$code" = 200 ] && break
  [ "$code" = 428 ] || [ "$code" = 429 ] || fail "poll answered $code"
  sleep 5
done
[ "$code" = 200 ] || fail "sign-in never completed"
curl -sf -b "$JAR" "$ARENA/v1/me" | tee "$W/me.json" | python3 -c '
import sys, json
d = json.load(sys.stdin)
assert d["email"] == sys.argv[1], d
assert d["handle"].startswith("erin"), d
assert d["role"] == "admin", d
print("signed in as @%s <%s>, %s" % (d["handle"], d["email"], d["role"]))' "$ERIN" || fail "wrong account: $(cat "$W/me.json")"

step "the arena kept no AgentSkillsPro key"
curl -sf "$ASP/v1/auth/keys" -H "authorization: Bearer $ERIN_SESSION" | python3 -c '
import sys, json
d = json.load(sys.stdin)
keys = d.get("keys", d) if isinstance(d, dict) else d
live = [k for k in keys if not k.get("revoked_at")]
assert not live, "live keys: %s" % live
print("no live AgentSkillsPro keys for erin")'

# --- 3. The CLI and the skillsarena instance ----------------------------------

step "skillsarena login --url (device flow, approved in erin's browser session)"
$S login --url "$ARENA" > "$W/login2.out" 2>&1 &
LOGIN_PID=$!
for _ in $(seq 1 40); do grep -q "enter the code" "$W/login2.out" && break; sleep 0.25; done
CODE=$(sed -n 's/.*enter the code *//p' "$W/login2.out" | tr -d '[:space:]')
[ -n "$CODE" ] || fail "no device code: $(cat "$W/login2.out")"
curl -sf -b "$JAR" -X POST "${H[@]}" "$ARENA/v1/auth/device/approve" -d "{\"user_code\":\"$CODE\",\"approve\":true}" >/dev/null
wait "$LOGIN_PID" || fail "instance login failed: $(cat "$W/login2.out")"
cat "$W/login2.out"
$S whoami | tee "$W/who2.out"
grep -q "$ERIN" "$W/who2.out" || fail "whoami on the arena doesn't show erin"

step "publish to the arena and install it"
$S publish "$W/skill" | tee "$W/pub3.out"
HANDLE=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["handle"])' "$W/me.json")
grep -q "published @$HANDLE/$SLUG 1.0.0" "$W/pub3.out" || fail "arena publish didn't confirm"
(cd "$W" && $S install "@$HANDLE/$SLUG")
[ -f "$W/.claude/skills/$SLUG/references/currencies.md" ] || fail "install didn't write the skill's files"

step "logout from the arena revokes its key"
KEY=$(saved_token "$ARENA")
$S logout
code=$(curl -s -o /dev/null -w '%{http_code}' "$ARENA/v1/auth/session" -H "authorization: Bearer $KEY")
[ "$code" = 401 ] || fail "the arena key still works after logout (HTTP $code)"

printf '\nPASS: skillsarena against AgentSkillsPro %s\n' "$ASP"
