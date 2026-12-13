#!/usr/bin/env bash
# Local smoke test of the admin master-data API (SPEC-002b). Run it with `make smoke-admin-local`.
# Seeds local D1 (admin/.wrangler/state), takes a snapshot of that state, creates a throwaway admin user,
# runs the real admin Worker with `wrangler dev`, logs in, and exercises every write, error path and header
# with curl, then the SPEC-003c knowledge release routes (upload cap, revisions, review states, owner-only
# publication, audit rows). It then runs the client Worker on the same state and checks that the public GETs show the changes.
# At the end it stops every Worker it started and restores the snapshot, so the seeded state is back.
# Local only: it never touches staging or prod. Workers Cache is not exercised locally (D13), so the 10-minute
# public lag of D05 is documented, not measured, here.
set -euo pipefail

BACKEND_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ADMIN_PORT="${SMOKE_ADMIN_PORT:-8789}"
CLIENT_PORT="${SMOKE_PORT:-8788}"
ADMIN="http://127.0.0.1:${ADMIN_PORT}"
CLIENT="http://127.0.0.1:${CLIENT_PORT}"
ORIGIN="http://localhost:3000" # listed in ALLOWED_ORIGINS of admin/wrangler.toml [vars] (dev)
EVIL_ORIGIN="https://evil.example"
STATE_DIR="${BACKEND_DIR}/admin/.wrangler/state"
SNAP_DIR="${BACKEND_DIR}/target/tmp/smoke-admin/state-snapshot"
STARTUP_TIMEOUT="${SMOKE_STARTUP_TIMEOUT:-600}"
PUBLIC_CACHE="public, max-age=600"
WORK_DIR="$(mktemp -d -t smoke-admin-master-data.XXXXXX)"
AUTH_HDR="${WORK_DIR}/auth.hdr"
LOGIN_BODY="${WORK_DIR}/login.json"
START_SECS="$(date +%s)"
TODAY_START="$(TZ=Asia/Bangkok date +%F)"
FAILS=0
ADMIN_PID=""
CLIENT_PID=""
SNAPSHOT_TAKEN=""
BASELINE=""
TOKEN=""
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export WRANGLER_SEND_METRICS=false

ok() { echo "ok    $*"; }
fail() {
  echo "FAIL  $*"
  FAILS=$((FAILS + 1))
}

# check LABEL EXPECTED ACTUAL
check() {
  if [[ "$2" == "$3" ]]; then ok "$1"; else fail "$1: expected '$2', got '$3'"; fi
}

# check_any LABEL ACTUAL EXPECTED_1 EXPECTED_2: passes when ACTUAL equals either value (Bangkok date can roll over).
check_any() {
  if [[ "$2" == "$3" || "$2" == "$4" ]]; then ok "$1"; else fail "$1: expected '$3' or '$4', got '$2'"; fi
}

# check_has LABEL NEEDLE HAYSTACK
check_has() {
  if [[ "$3" == *"$2"* ]]; then ok "$1"; else fail "$1: expected '$3' to contain '$2'"; fi
}

# check_lacks LABEL NEEDLE HAYSTACK
check_lacks() {
  if [[ "$3" != *"$2"* ]]; then ok "$1"; else fail "$1: expected '$3' not to contain '$2'"; fi
}

# check_empty LABEL: the last response body is empty (204).
check_empty() {
  if [[ ! -s "${WORK_DIR}/b" ]]; then ok "$1"; else fail "$1: expected an empty body"; fi
}

# header NAME: value of that header in the last response, empty if absent.
header() {
  grep -i "^$1:" "${WORK_DIR}/h" | head -n 1 | cut -d ' ' -f 2- | tr -d '\r' || true
}

# js EXPR: evaluates a JavaScript expression over the last body, parsed as `b`.
js() {
  node -e 'let b; try { b = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); } catch (e) { console.log("<not json>"); process.exit(0); } try { console.log(new Function("b", "return (" + process.argv[2] + ");")(b)); } catch (e) { console.log("<js error>"); }' "${WORK_DIR}/b" "$1"
}

# keep NAME: saves the last body as ${WORK_DIR}/keep-NAME.json.
keep() { cp "${WORK_DIR}/b" "${WORK_DIR}/keep-$1.json"; }

# mk EXPR [JSON_FILE]: writes the JSON value of EXPR (`last` is the parsed JSON_FILE) to a new file and prints its path.
mk() {
  local f
  f="$(mktemp "${WORK_DIR}/body.XXXXXX")"
  node -e 'const fs = require("fs"); const last = process.argv[2] ? JSON.parse(fs.readFileSync(process.argv[2], "utf8")) : null; const out = new Function("last", "return (" + process.argv[1] + ");")(last); process.stdout.write(JSON.stringify(out));' "$1" "${2:-}" >"$f"
  echo "$f"
}

# send MODE METHOD PATH [BODY_FILE]: MODE is auth (bearer header file) or anon. CALL_ORIGIN, if set, adds an Origin header.
send() {
  local mode="$1" method="$2" path="$3" body="${4:-}"
  local args=(-s --max-time 60 -X "$method" -D "${WORK_DIR}/h" -o "${WORK_DIR}/b" -w '%{http_code}')
  if [[ "$mode" == auth ]]; then args+=(-H "@${AUTH_HDR}"); fi
  if [[ -n "${CALL_ORIGIN:-}" ]]; then args+=(-H "Origin: ${CALL_ORIGIN}"); fi
  if [[ -n "$body" ]]; then args+=(-H 'Content-Type: application/json' -H 'Expect:' --data-binary "@${body}"); fi
  curl "${args[@]}" "${ADMIN}${path}"
}
call() { send auth "$@"; }
anon() { send anon "$@"; }

# ok_call LABEL STATUS METHOD PATH [BODY_FILE]: authenticated call, expects STATUS and no-store.
ok_call() {
  local label="$1" want="$2"
  shift 2
  check "$label status" "$want" "$(call "$@")"
  check "$label Cache-Control" no-store "$(header Cache-Control)"
}

# err_call LABEL STATUS CODE METHOD PATH [BODY_FILE]: authenticated call, expects the error envelope.
err_call() {
  local label="$1" want="$2" code="$3"
  shift 3
  check "$label status" "$want" "$(call "$@")"
  check "$label code" "$code" "$(js 'b.code')"
  check "$label Cache-Control" no-store "$(header Cache-Control)"
}

# anon_err LABEL STATUS CODE METHOD PATH [BODY_FILE]: call without a token, expects the error envelope.
anon_err() {
  local label="$1" want="$2" code="$3"
  shift 3
  check "$label status" "$want" "$(anon "$@")"
  check "$label code" "$code" "$(js 'b.code')"
  check "$label Cache-Control" no-store "$(header Cache-Control)"
}

# same_item EXPR: EXPR picks an item from the list kept as rt-before and from the last body; they must be equal.
same_item() {
  node -e 'const fs = require("fs"); const pick = new Function("last", "return (" + process.argv[1] + ");"); const canon = (v) => Array.isArray(v) ? "[" + v.map(canon).join(",") + "]" : v && typeof v === "object" ? "{" + Object.keys(v).sort().map((k) => JSON.stringify(k) + ":" + canon(v[k])).join(",") + "}" : JSON.stringify(v); const a = pick(JSON.parse(fs.readFileSync(process.argv[2], "utf8"))); const c = pick(JSON.parse(fs.readFileSync(process.argv[3], "utf8"))); console.log(canon(a) === canon(c));' "$1" "${WORK_DIR}/keep-rt-before.json" "${WORK_DIR}/b"
}

# roundtrip LABEL LIST_PATH ITEM_EXPR PUT_PATH: GET the list, PUT one item back unchanged, GET again, compare (scenario 26).
roundtrip() {
  local label="$1" list="$2" item="$3" put="$4" body
  check "$label GET status" 200 "$(call GET "$list")"
  keep rt-before
  body="$(mk "$item" "${WORK_DIR}/keep-rt-before.json")"
  ok_call "$label PUT back unchanged" 200 PUT "$put" "$body"
  check "$label GET again status" 200 "$(call GET "$list")"
  check "$label stored row is unchanged" true "$(same_item "$item")"
}

# d1_query SQL: runs one statement on the local D1 state and prints the result rows as a JSON array.
d1_query() {
  local out="${WORK_DIR}/d1.json" err="${WORK_DIR}/d1.err"
  if ! (cd "${BACKEND_DIR}/admin" && npx wrangler d1 execute DB --local --persist-to "$STATE_DIR" --json --command "$1") >"$out" 2>"$err"; then
    echo "wrangler d1 execute failed:" >&2
    cat "$err" >&2
    return 1
  fi
  node -e 'const r = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(JSON.stringify(r[0].results));' "$out"
}

STATE_SQL="SELECT (SELECT COUNT(*) FROM users) AS users, (SELECT COUNT(*) FROM sessions) AS sessions, (SELECT COUNT(*) FROM audit_events) AS audit_events, (SELECT COUNT(*) FROM cards) AS cards, (SELECT COUNT(*) FROM love_statuses) AS love_statuses, (SELECT COUNT(*) FROM suggestions) AS suggestions, (SELECT keyword FROM cards WHERE id = 'the-fool') AS keyword, (SELECT version FROM daily_meta WHERE id = 1) AS daily_version"

# stop_dev PID PORT: stops one wrangler dev and waits until its port is free.
stop_dev() {
  local pid="$1" port="$2" i
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  pkill -f "wrangler dev --ip 127.0.0.1 --port ${port}" 2>/dev/null || true
  for i in $(seq 1 20); do
    if ! curl -s -o /dev/null --max-time 1 "http://127.0.0.1:${port}/"; then return 0; fi
    sleep 1
  done
  pkill -9 -f "wrangler dev --ip 127.0.0.1 --port ${port}" 2>/dev/null || true
  lsof -ti "tcp:${port}" -sTCP:LISTEN 2>/dev/null | xargs kill -9 2>/dev/null || true
}

# wait_ready URL PID LOG: waits until URL answers, or prints the log and exits.
wait_ready() {
  local url="$1" pid="$2" log="$3" i
  for i in $(seq 1 "$STARTUP_TIMEOUT"); do
    if curl -s -o /dev/null --max-time 2 "$url"; then return 0; fi
    if ! kill -0 "$pid" 2>/dev/null; then break; fi
    sleep 1
  done
  echo "Worker did not start; wrangler dev log:"
  cat "$log"
  exit 1
}

restore_state() {
  case "$STATE_DIR" in
    */admin/.wrangler/state) ;;
    *)
      echo "refusing to restore an unexpected state directory: ${STATE_DIR}"
      return 1
      ;;
  esac
  rm -rf "$STATE_DIR" && cp -R "$SNAP_DIR" "$STATE_DIR" && rm -rf "$SNAP_DIR"
}

# cleanup runs on every exit, also after a failed check or an interrupt: stop the Workers, restore the snapshot, verify it.
cleanup() {
  local rc=$?
  trap - EXIT
  set +e
  if [[ -n "$CLIENT_PID" ]]; then stop_dev "$CLIENT_PID" "$CLIENT_PORT"; fi
  if [[ -n "$ADMIN_PID" ]]; then stop_dev "$ADMIN_PID" "$ADMIN_PORT"; fi
  if [[ -n "$SNAPSHOT_TAKEN" ]]; then
    echo "== restore the seeded local D1 state"
    if restore_state; then
      after="$(d1_query "$STATE_SQL")"
      if [[ "$after" == "$BASELINE" ]]; then
        ok "restore: local D1 matches the seeded state taken before the run"
      else
        fail "restore: before ${BASELINE}, after ${after}"
        rc=1
      fi
    else
      echo "restore failed; run: rm -rf admin/.wrangler/state && cp -R target/tmp/smoke-admin/state-snapshot admin/.wrangler/state"
      rc=1
    fi
  fi
  rm -rf "$WORK_DIR"
  exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

cd "$BACKEND_DIR"
for tool in node curl npx lsof make; do
  command -v "$tool" >/dev/null || {
    echo "missing tool: ${tool}"
    exit 1
  }
done
if [[ ! -f admin/.dev.vars ]]; then
  echo "admin/.dev.vars is missing; copy admin/.dev.vars.example to admin/.dev.vars first"
  exit 1
fi
if ! grep -q '^PASSWORD_PEPPER=' admin/.dev.vars; then
  echo "admin/.dev.vars has no PASSWORD_PEPPER line"
  exit 1
fi
# create-user reads PASSWORD_PEPPER from the environment first; wrangler dev reads admin/.dev.vars. Make both use the file.
unset PASSWORD_PEPPER KEY_ENCRYPTION_KEY
if [[ -d "$SNAP_DIR" ]]; then
  echo "a previous smoke run did not finish. Restore the dev database, then run again:"
  echo "  rm -rf admin/.wrangler/state && cp -R target/tmp/smoke-admin/state-snapshot admin/.wrangler/state && rm -rf target/tmp/smoke-admin"
  exit 2
fi
for port in "$ADMIN_PORT" "$CLIENT_PORT"; do
  if curl -s -o /dev/null --max-time 1 "http://127.0.0.1:${port}/"; then
    echo "port ${port} is already in use; stop the other process or set SMOKE_ADMIN_PORT and SMOKE_PORT"
    exit 2
  fi
done

echo "== migrate and seed local D1"
make migrate-local
make seed-local
mkdir -p "$(dirname "$SNAP_DIR")"
BASELINE="$(d1_query "$STATE_SQL")"
cp -R "$STATE_DIR" "$SNAP_DIR"
SNAPSHOT_TAKEN=1
echo "info  baseline ${BASELINE}"

SMOKE_EMAIL="smoke-admin-$(node -e 'process.stdout.write(require("crypto").randomBytes(4).toString("hex"))')@example.test"
SMOKE_PASSWORD="$(node -e 'process.stdout.write(require("crypto").randomBytes(18).toString("base64url"))')"
echo "== create the throwaway admin ${SMOKE_EMAIL} in the local D1 (the password is random and never printed)"
printf '%s\n' "$SMOKE_PASSWORD" | make create-user EMAIL="$SMOKE_EMAIL" ROLE=admin ENV=dev

echo "== start the admin Worker on ${ADMIN} (first build can take minutes)"
(cd admin && exec npx wrangler dev --ip 127.0.0.1 --port "$ADMIN_PORT" --persist-to "$STATE_DIR") >"${WORK_DIR}/admin-dev.log" 2>&1 &
ADMIN_PID=$!
wait_ready "${ADMIN}/.well-known/jwks.json" "$ADMIN_PID" "${WORK_DIR}/admin-dev.log"

echo "== log in through the admin Worker"
EMAIL="$SMOKE_EMAIL" PASSWORD="$SMOKE_PASSWORD" node -e 'process.stdout.write(JSON.stringify({ email: process.env.EMAIL, password: process.env.PASSWORD }))' >"$LOGIN_BODY"
chmod 600 "$LOGIN_BODY"
unset SMOKE_PASSWORD
status="$(curl -s -X POST -D "${WORK_DIR}/h" -o "${WORK_DIR}/b" -w '%{http_code}' -H 'Content-Type: application/json' --data-binary "@${LOGIN_BODY}" "${ADMIN}/v1/auth/login")"
rm -f "$LOGIN_BODY"
check "login status" 200 "$status"
if [[ "$status" != 200 ]]; then
  echo "login failed with code $(js 'b.code')"
  exit 1
fi
TOKEN="$(js 'b.access_token')"
printf 'Authorization: Bearer %s\n' "$TOKEN" >"$AUTH_HDR"
chmod 600 "$AUTH_HDR"
check "login role" admin "$(js 'b.role')"
check "login Cache-Control" no-store "$(header Cache-Control)"
check "access token has three parts" true "$([[ "$TOKEN" == *.*.* ]] && echo true || echo false)"
unset TOKEN
check "GET /v1/me status" 200 "$(call GET /v1/me)"
ACTOR_ID="$(js 'b.id')"
if [[ ! "$ACTOR_ID" =~ ^[0-9a-f-]{36}$ ]]; then
  echo "unexpected user id in /v1/me"
  exit 1
fi

printf '{}' >"${WORK_DIR}/empty.json"
EMPTY="${WORK_DIR}/empty.json"
BIG="${WORK_DIR}/big.json"
node -e 'process.stdout.write("{\"pad\":\"" + "a".repeat(65527) + "\"}")' >"$BIG"
check "oversize body size" 65537 "$(wc -c <"$BIG" | tr -d ' ')"

echo "== no token: 401 and nothing changes"
for spec in "POST /v1/admin/categories" "PUT /v1/admin/cards/the-fool" "DELETE /v1/admin/positions/past" "GET /v1/admin/cards" "PUT /v1/admin/daily-metadata"; do
  read -r method path <<<"$spec"
  body=""
  if [[ "$method" == POST || "$method" == PUT ]]; then body="$EMPTY"; fi
  anon_err "no token ${method} ${path}" 401 UNAUTHORIZED "$method" "$path" "$body"
done

echo "== 405 METHOD_NOT_ALLOWED and 404 NOT_FOUND (D15, scenario B1)"
anon_err "DELETE /v1/admin/reading-config" 405 METHOD_NOT_ALLOWED DELETE /v1/admin/reading-config
check_has "DELETE /v1/admin/reading-config Allow has GET" GET "$(header Allow)"
check_lacks "DELETE /v1/admin/reading-config Allow lacks DELETE" DELETE "$(header Allow)"
anon_err "POST /v1/me" 405 METHOD_NOT_ALLOWED POST /v1/me
check_has "POST /v1/me Allow has GET" GET "$(header Allow)"
anon_err "DELETE /v1/admin/cards" 405 METHOD_NOT_ALLOWED DELETE /v1/admin/cards
check_has "DELETE /v1/admin/cards Allow has POST" POST "$(header Allow)"
check_lacks "DELETE /v1/admin/cards Allow lacks DELETE" DELETE "$(header Allow)"
anon_err "PATCH /v1/admin/cards/the-fool" 405 METHOD_NOT_ALLOWED PATCH /v1/admin/cards/the-fool
check_has "PATCH /v1/admin/cards/the-fool Allow has PUT" PUT "$(header Allow)"
check_lacks "PATCH /v1/admin/cards/the-fool Allow lacks PATCH" PATCH "$(header Allow)"
anon_err "GET /v1/admin/daily-metadata" 405 METHOD_NOT_ALLOWED GET /v1/admin/daily-metadata
check_has "GET /v1/admin/daily-metadata Allow has PUT" PUT "$(header Allow)"
anon_err "POST /v1/admin/nope" 404 NOT_FOUND POST /v1/admin/nope
anon_err "GET /v1/admin/nope" 404 NOT_FOUND GET /v1/admin/nope
anon_err "DELETE /v1/nope" 404 NOT_FOUND DELETE /v1/nope

echo "== 413, CORS and Origin rules"
err_call "oversize POST /v1/admin/categories" 413 PAYLOAD_TOO_LARGE POST /v1/admin/categories "$BIG"
status="$(curl -s -X OPTIONS -D "${WORK_DIR}/h" -o "${WORK_DIR}/b" -w '%{http_code}' -H "Origin: ${ORIGIN}" -H 'Access-Control-Request-Method: PUT' "${ADMIN}/v1/admin/cards/the-fool")"
check "preflight status" 204 "$status"
check "preflight Allow-Methods" "GET, POST, PUT, DELETE, OPTIONS" "$(header Access-Control-Allow-Methods)"
check "preflight Allow-Origin" "$ORIGIN" "$(header Access-Control-Allow-Origin)"
CALL_ORIGIN="$EVIL_ORIGIN" err_call "PUT with a foreign Origin" 403 FORBIDDEN PUT /v1/admin/cards/the-fool "$EMPTY"
CALL_ORIGIN="$ORIGIN" err_call "DELETE of a missing position with an allowed Origin" 404 NOT_FOUND DELETE /v1/admin/positions/zz_none
check "allowed Origin is echoed on a write" "$ORIGIN" "$(header Access-Control-Allow-Origin)"

echo "== admin reads: 200, no-store, counts, write shapes"
for path in /v1/admin/cards /v1/admin/daily-cards /v1/admin/card-art /v1/admin/reading-config; do
  ok_call "GET ${path}" 200 GET "$path"
  check "GET ${path} without Access-Control-Allow-Origin" "" "$(header Access-Control-Allow-Origin)"
done
ok_call "GET cards" 200 GET /v1/admin/cards
check "cards count" 78 "$(js 'b.length')"
check "cards are ordered by sort_order" true "$(js 'b.every((c, i) => i === 0 || b[i - 1].sort_order <= c.sort_order)')"
check "cards carry every love status key" true "$(js 'b.every(c => Object.keys(c.meanings).length === 6 && Object.keys(c.details).length === 6)')"
ok_call "GET daily-cards" 200 GET /v1/admin/daily-cards
check "daily cards count" 78 "$(js 'b.cards.length')"
check "daily version (seed)" daily-v1-draft-2026-10-20 "$(js 'b.version')"
check "daily updated (seed)" 2026-10-20 "$(js 'b.updated')"
check "daily the-fool missing_fields" content.love_by_status.complicated "$(js 'b.cards.find(c => c.card_id === "the-fool").missing_fields.join()')"
ok_call "GET card-art" 200 GET /v1/admin/card-art
check "card-art count" 74 "$(js 'b.cards.length')"
ok_call "GET reading-config" 200 GET /v1/admin/reading-config
check "categories" 4 "$(js 'b.categories.length')"
check "situations (non-love)" 9 "$(js 'b.situations.length')"
check "suggestions" 12 "$(js 'b.suggestions.length')"
check "positions" 3 "$(js 'b.positions.length')"
check "love statuses" 6 "$(js 'b.love_statuses.length')"

echo "== round trip: PUT back what GET returned, stored row unchanged, no changed fields (scenario 26, scenario 24)"
TODAY_BEFORE="$(TZ=Asia/Bangkok date +%F)"
roundtrip card /v1/admin/cards 'last.find(c => c.id === "the-fool")' /v1/admin/cards/the-fool
roundtrip "daily card" /v1/admin/daily-cards 'last.cards.find(c => c.card_id === "the-fool")' /v1/admin/daily-cards/the-fool
TODAY_AFTER="$(TZ=Asia/Bangkok date +%F)"
ok_call "GET daily-cards after a daily write" 200 GET /v1/admin/daily-cards
check_any "daily updated is today in Bangkok" "$(js 'b.updated')" "$TODAY_BEFORE" "$TODAY_AFTER"
check_any "daily version date is bumped" "$(js 'b.version')" "daily-v1-draft-${TODAY_BEFORE}" "daily-v1-draft-${TODAY_AFTER}"
roundtrip "card art" /v1/admin/card-art 'last.cards.find(c => c.id === "the-fool")' /v1/admin/card-art/the-fool
roundtrip category /v1/admin/reading-config 'last.categories.find(c => c.key === "work")' /v1/admin/categories/work
roundtrip situation /v1/admin/reading-config 'last.situations.find(s => s.key === "current_job")' /v1/admin/situations/current_job
roundtrip suggestion /v1/admin/reading-config 'last.suggestions.find(s => s.id === "love-1")' /v1/admin/suggestions/love-1
roundtrip position /v1/admin/reading-config 'last.positions.find(p => p.key === "past")' /v1/admin/positions/past
roundtrip "love status" /v1/admin/reading-config 'last.love_statuses.find(s => s.key === "single")' /v1/admin/love-statuses/single
roundtrip "daily metadata" /v1/admin/daily-cards '({ schema_version: last.schema_version, status: last.status, scope: last.scope, auto_fallback_to_general_or_spread: last.auto_fallback_to_general_or_spread })' /v1/admin/daily-metadata

echo "== cards (scenarios 7, 11, 12, 14, 19, 29)"
ok_call "GET cards" 200 GET /v1/admin/cards
keep cards
KEEP_CARDS="${WORK_DIR}/keep-cards.json"
THE_FOOL='last.find(c => c.id === "the-fool")'
F="$(mk "Object.assign({}, ${THE_FOOL}, { keyword: \"Smoke keyword\" })" "$KEEP_CARDS")"
ok_call "PUT the-fool keyword" 200 PUT /v1/admin/cards/the-fool "$F"
check "PUT the-fool response keyword" "Smoke keyword" "$(js 'b.keyword')"
F="$(mk "${THE_FOOL}" "$KEEP_CARDS")"
err_call "POST a card with an existing id" 409 CONFLICT POST /v1/admin/cards "$F"
bad_cases=(
  'empty name|{ name: "" }'
  'details of 2001 characters|{ details: { single: "x".repeat(2001) } }'
  'unknown field|{ extra_field: 1 }'
  'foreign art URL|{ art: "https://evil.example/x.webp" }'
  'bell character in name|{ name: "a\u0007b" }'
  'sort_order 10001|{ sort_order: 10001 }'
)
for entry in "${bad_cases[@]}"; do
  label="${entry%%|*}"
  patch="${entry#*|}"
  F="$(mk "Object.assign({}, ${THE_FOOL}, { id: \"smoke-bad\" }, ${patch})" "$KEEP_CARDS")"
  err_call "invalid card (${label})" 400 VALIDATION_FAILED POST /v1/admin/cards "$F"
done
F="$(mk "Object.assign({}, ${THE_FOOL}, { id: \"smoke-bad\", meanings: { widowed: \"x\" } })" "$KEEP_CARDS")"
err_call "card with an unknown love status key" 400 INVALID_REFERENCE POST /v1/admin/cards "$F"
F="$(mk "Object.assign({}, ${THE_FOOL}, { art: null })" "$KEEP_CARDS")"
err_call "PUT the-fool with art null while it has an art entry" 409 CONFLICT PUT /v1/admin/cards/the-fool "$F"
F="$(mk "Object.assign({}, ${THE_FOOL}, { art: \"/cards/v3/the-fool-new.webp\" })" "$KEEP_CARDS")"
err_call "PUT the-fool with another art while it has an art entry" 409 CONFLICT PUT /v1/admin/cards/the-fool "$F"
err_call "DELETE the-fool (daily and art entries)" 409 CONFLICT DELETE /v1/admin/cards/the-fool
ok_call "GET cards after the rejected writes" 200 GET /v1/admin/cards
check "cards count is unchanged" 78 "$(js 'b.length')"
check "the-fool art is unchanged" /cards/v3/the-fool-e11e1ee168a4.webp "$(js 'b.find(c => c.id === "the-fool").art')"

echo "== a new card with art entry and daily entry: create, update, delete order (scenarios 14, 17, 19, 29)"
CARD_BODY="$(mk '({ id: "smoke-card", name: "Smoke card", keyword: "smoke", art: "/cards/v3/smoke-card.webp", meanings: { single: "smoke meaning" }, details: { single: "smoke detail" }, sort_order: 9000 })')"
ART_BODY="$(mk '({ id: "smoke-card", art: "/cards/v3/smoke-card.webp", width: 600, height: 900, renderedWidth: 600, renderedHeight: 900, sha256: "0".repeat(64), bytes: 1234 })')"
ok_call "POST card smoke-card" 201 POST /v1/admin/cards "$CARD_BODY"
F="$(mk 'Object.assign({}, last, { art: "/cards/v3/other.webp" })' "$ART_BODY")"
err_call "POST art entry whose art differs from its card" 400 VALIDATION_FAILED POST /v1/admin/card-art "$F"
F="$(mk 'Object.assign({}, last, { id: "nope-card", art: "/cards/v3/nope-card.webp" })' "$ART_BODY")"
err_call "POST art entry for a missing card" 400 INVALID_REFERENCE POST /v1/admin/card-art "$F"
ok_call "POST art entry" 201 POST /v1/admin/card-art "$ART_BODY"
err_call "POST a second art entry for the same card" 409 CONFLICT POST /v1/admin/card-art "$ART_BODY"
F="$(mk 'Object.assign({}, last, { bytes: 2345 })' "$ART_BODY")"
ok_call "PUT art entry" 200 PUT /v1/admin/card-art/smoke-card "$F"
F="$(mk 'Object.assign({}, last, { art: null })' "$CARD_BODY")"
err_call "PUT smoke-card with art null while it has an art entry" 409 CONFLICT PUT /v1/admin/cards/smoke-card "$F"
ok_call "GET daily-cards" 200 GET /v1/admin/daily-cards
keep daily
VERSION_BEFORE="$(js 'b.version')"
DAILY_BODY="$(mk 'Object.assign({}, last.cards.find(c => c.card_id === "the-fool"), { card_id: "smoke-card", name: "Smoke card", sort_order: 9000 })' "${WORK_DIR}/keep-daily.json")"
F="$(mk 'Object.assign({}, last, { card_id: "nope-card" })' "$DAILY_BODY")"
err_call "POST daily entry for a missing card" 400 INVALID_REFERENCE POST /v1/admin/daily-cards "$F"
ok_call "GET daily-cards after the rejected write" 200 GET /v1/admin/daily-cards
check "daily count is unchanged" 78 "$(js 'b.cards.length')"
check "daily version is unchanged by the rejected write" "$VERSION_BEFORE" "$(js 'b.version')"
ok_call "POST daily entry (the body carries missing_fields, which is ignored)" 201 POST /v1/admin/daily-cards "$DAILY_BODY"
F="$(mk 'Object.assign({}, last, { content: Object.assign({}, last.content, { theme: "smoke theme" }) })' "$DAILY_BODY")"
ok_call "PUT daily entry" 200 PUT /v1/admin/daily-cards/smoke-card "$F"
err_call "DELETE smoke-card with daily and art entries" 409 CONFLICT DELETE /v1/admin/cards/smoke-card
ok_call "DELETE daily entry" 204 DELETE /v1/admin/daily-cards/smoke-card
check_empty "DELETE daily entry has an empty body"
err_call "DELETE smoke-card with an art entry" 409 CONFLICT DELETE /v1/admin/cards/smoke-card
ok_call "DELETE art entry" 204 DELETE /v1/admin/card-art/smoke-card
check_empty "DELETE art entry has an empty body"
ok_call "DELETE smoke-card" 204 DELETE /v1/admin/cards/smoke-card
check_empty "DELETE card has an empty body"
err_call "DELETE smoke-card again" 404 NOT_FOUND DELETE /v1/admin/cards/smoke-card
ok_call "GET cards" 200 GET /v1/admin/cards
check "cards count is back to 78" 78 "$(js 'b.length')"
ok_call "GET daily-cards" 200 GET /v1/admin/daily-cards
check "daily count is back to 78" 78 "$(js 'b.cards.length')"
ok_call "GET card-art" 200 GET /v1/admin/card-art
check "card-art count is back to 74" 74 "$(js 'b.cards.length')"

echo "== daily metadata"
F="$(mk '({ schema_version: 1, status: "smoke_reviewed", scope: "smoke scope", auto_fallback_to_general_or_spread: true })')"
ok_call "PUT daily metadata" 200 PUT /v1/admin/daily-metadata "$F"
check "daily metadata status" smoke_reviewed "$(js 'b.status')"
TODAY_NOW="$(TZ=Asia/Bangkok date +%F)"
check_any "daily metadata version date" "$(js 'b.version')" "daily-v1-draft-${TODAY_BEFORE}" "daily-v1-draft-${TODAY_NOW}"
F="$(mk '({ schema_version: 0, status: "s", scope: "s", auto_fallback_to_general_or_spread: false })')"
err_call "PUT daily metadata with schema_version 0" 400 VALIDATION_FAILED PUT /v1/admin/daily-metadata "$F"

echo "== positions"
POS_BODY="$(mk '({ key: "smoke_pos", label: "Smoke position", sort_order: 900 })')"
ok_call "POST position" 201 POST /v1/admin/positions "$POS_BODY"
err_call "POST a position with an existing key" 409 CONFLICT POST /v1/admin/positions "$POS_BODY"
F="$(mk 'Object.assign({}, last, { label: "Smoke position 2" })' "$POS_BODY")"
ok_call "PUT position" 200 PUT /v1/admin/positions/smoke_pos "$F"
F="$(mk 'Object.assign({}, last, { key: "smoke_other" })' "$POS_BODY")"
err_call "PUT position with another key in the body" 400 VALIDATION_FAILED PUT /v1/admin/positions/smoke_pos "$F"
F="$(mk 'Object.assign({}, last, { key: "smoke_none" })' "$POS_BODY")"
err_call "PUT a missing position" 404 NOT_FOUND PUT /v1/admin/positions/smoke_none "$F"
ok_call "DELETE position" 204 DELETE /v1/admin/positions/smoke_pos
check_empty "DELETE position has an empty body"
err_call "DELETE the position again" 404 NOT_FOUND DELETE /v1/admin/positions/smoke_pos

echo "== categories, situations, suggestions and the D10 category delete (scenarios 15, 16, 18, 21)"
CAT_BODY="$(mk '({ key: "smoke_cat", label: "Smoke category", icon: "*", hint: "Smoke hint", sort_order: 900 })')"
ok_call "POST category" 201 POST /v1/admin/categories "$CAT_BODY"
F="$(mk 'Object.assign({}, last, { key: "smoke_other" })' "$CAT_BODY")"
err_call "PUT category with another key in the body" 400 VALIDATION_FAILED PUT /v1/admin/categories/smoke_cat "$F"
F="$(mk 'Object.assign({}, last, { key: "smoke_none" })' "$CAT_BODY")"
err_call "PUT a missing category" 404 NOT_FOUND PUT /v1/admin/categories/smoke_none "$F"
err_call "DELETE a missing category" 404 NOT_FOUND DELETE /v1/admin/categories/smoke_none
SIT_BODY="$(mk '({ key: "smoke_sit", category: "smoke_cat", label: "Smoke situation", sort_order: 900 })')"
ok_call "POST situation" 201 POST /v1/admin/situations "$SIT_BODY"
F="$(mk 'Object.assign({}, last, { key: "smoke_bad", category: "love" })' "$SIT_BODY")"
err_call "POST situation with category love" 400 VALIDATION_FAILED POST /v1/admin/situations "$F"
F="$(mk 'Object.assign({}, last, { key: "smoke_bad", category: "smoke_nope" })' "$SIT_BODY")"
err_call "POST situation with a missing category" 400 INVALID_REFERENCE POST /v1/admin/situations "$F"
F="$(mk 'Object.assign({}, last, { label: "Smoke situation 2" })' "$SIT_BODY")"
ok_call "PUT situation" 200 PUT /v1/admin/situations/smoke_sit "$F"
F="$(mk '({ key: "smoke_sit2", category: null, label: "Smoke situation B", sort_order: 901 })')"
ok_call "POST uncategorized situation" 201 POST /v1/admin/situations "$F"
ok_call "DELETE uncategorized situation" 204 DELETE /v1/admin/situations/smoke_sit2
check_empty "DELETE situation has an empty body"
SUG_BODY="$(mk '({ category: "smoke_cat", text: "Smoke question?", sort_order: 900 })')"
ok_call "POST suggestion" 201 POST /v1/admin/suggestions "$SUG_BODY"
SUG_ID="$(js 'b.id')"
check "suggestion id is a UUIDv4" true "$(js '/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(b.id)')"
if [[ ! "$SUG_ID" =~ ^[0-9a-f-]{36}$ ]]; then
  echo "unexpected suggestion id"
  exit 1
fi
F="$(mk 'Object.assign({}, last, { id: "client-chosen" })' "$SUG_BODY")"
err_call "POST suggestion with an id" 400 VALIDATION_FAILED POST /v1/admin/suggestions "$F"
F="$(mk "({ id: \"${SUG_ID}\", category: \"smoke_cat\", text: \"Smoke question 2?\", sort_order: 900 })")"
ok_call "PUT suggestion text" 200 PUT "/v1/admin/suggestions/${SUG_ID}" "$F"
F="$(mk '({ category: null, text: "Smoke question B?", sort_order: 901 })')"
ok_call "POST uncategorized suggestion" 201 POST /v1/admin/suggestions "$F"
SUG2_ID="$(js 'b.id')"
if [[ ! "$SUG2_ID" =~ ^[0-9a-f-]{36}$ ]]; then
  echo "unexpected second suggestion id"
  exit 1
fi
ok_call "DELETE uncategorized suggestion" 204 DELETE "/v1/admin/suggestions/${SUG2_ID}"
check_empty "DELETE suggestion has an empty body"
ok_call "DELETE category smoke_cat (D10)" 204 DELETE /v1/admin/categories/smoke_cat
check_empty "DELETE category has an empty body"
ok_call "GET reading-config after the category delete" 200 GET /v1/admin/reading-config
check "smoke_cat is gone" false "$(js 'b.categories.some(c => c.key === "smoke_cat")')"
check "smoke_other was never created" false "$(js 'b.categories.some(c => c.key === "smoke_other")')"
check "the situation is uncategorized" null "$(js 'b.situations.find(s => s.key === "smoke_sit").category')"
check "the suggestion is uncategorized" null "$(js "b.suggestions.find(s => s.id === \"${SUG_ID}\").category")"
check "the situation kept its updated label" "Smoke situation 2" "$(js 'b.situations.find(s => s.key === "smoke_sit").label')"

echo "== love statuses (scenarios 20, 23)"
LS_BODY="$(mk '({ key: "smoke_status", daily_label: "Smoke daily", reading_label: "Smoke reading", daily_sort_order: 900, reading_sort_order: 900 })')"
ok_call "POST love status" 201 POST /v1/admin/love-statuses "$LS_BODY"
err_call "POST a love status with an existing key" 409 CONFLICT POST /v1/admin/love-statuses "$LS_BODY"
ok_call "GET cards" 200 GET /v1/admin/cards
check "every card has meanings.smoke_status null" true "$(js 'b.every(c => c.meanings.smoke_status === null && c.details.smoke_status === null)')"
ok_call "GET daily-cards" 200 GET /v1/admin/daily-cards
check "every daily entry has love_by_status.smoke_status null" true "$(js 'b.cards.every(c => c.content.love_by_status.smoke_status === null)')"
TODAY_NOW="$(TZ=Asia/Bangkok date +%F)"
check_any "daily version date after the love status create" "$(js 'b.version')" "daily-v1-draft-${TODAY_BEFORE}" "daily-v1-draft-${TODAY_NOW}"
err_call "DELETE love status single (stored texts)" 409 CONFLICT DELETE /v1/admin/love-statuses/single
F="$(mk 'Object.assign({}, last, { key: "smoke_other" })' "$LS_BODY")"
err_call "PUT love status with another key in the body" 400 VALIDATION_FAILED PUT /v1/admin/love-statuses/smoke_status "$F"
F="$(mk 'Object.assign({}, last, { reading_label: "Smoke reading 2" })' "$LS_BODY")"
ok_call "PUT love status" 200 PUT /v1/admin/love-statuses/smoke_status "$F"
F="$(mk '({ key: "smoke_tmp", daily_label: "Smoke tmp", reading_label: "Smoke tmp", daily_sort_order: 901, reading_sort_order: 901 })')"
ok_call "POST temporary love status" 201 POST /v1/admin/love-statuses "$F"
ok_call "DELETE temporary love status" 204 DELETE /v1/admin/love-statuses/smoke_tmp
check_empty "DELETE love status has an empty body"
ok_call "GET reading-config" 200 GET /v1/admin/reading-config
check "love statuses are the 6 seeded plus smoke_status" 7 "$(js 'b.love_statuses.length')"

echo "== knowledge releases (SPEC-003c): upload cap, revisions, review states, owner-only publication"
K=/v1/admin/knowledge/releases
KMIN="${WORK_DIR}/k-min.json"
printf '{"schema_version":1,"release_id":"smoke-rel"}' >"$KMIN"
ok_call "GET releases" 200 GET "$K"
check "releases list has an active pointer" true "$(js 'Array.isArray(b.releases) && typeof b.active.generation === "number"')"
ok_call "PUT new draft smoke-rel" 201 PUT "$K/smoke-rel" "$KMIN"
check "new draft state" draft "$(js 'b.state')"
check "new draft revision" 1 "$(js 'b.revision')"
ok_call "PUT replace smoke-rel at revision 1" 200 PUT "$K/smoke-rel?revision=1" "$KMIN"
check "replaced draft revision" 2 "$(js 'b.revision')"
err_call "PUT smoke-rel with a stale revision" 409 CONFLICT PUT "$K/smoke-rel?revision=1" "$KMIN"
check "stale revision reports the current revision" 2 "$(js 'b.details.current_revision')"
ok_call "GET smoke-rel with readiness" 200 GET "$K/smoke-rel"
check "readiness has counts and issues" true "$(js 'typeof b.readiness.unconfirmed === "number" && Array.isArray(b.readiness.issues)')"
ok_call "GET smoke-rel content" 200 GET "$K/smoke-rel/content"
check "content embeds the stored release" smoke-rel "$(js 'b.release.release_id')"
KBIG="${WORK_DIR}/k-big.json"
node -e 'const head = "{\"schema_version\":1,\"release_id\":\"smoke-big\"}"; process.stdout.write(head + " ".repeat(2097153 - head.length));' >"$KBIG"
check "oversize upload size" 2097153 "$(wc -c <"$KBIG" | tr -d ' ')"
# wrangler dev (workerd) may close the connection while the unread 2 MiB body is still streaming, so curl sometimes loses the 413 body or status. Retry until a whole answer arrives.
KSTATUS=""
for _ in 1 2 3 4 5 6 7 8; do
  rm -f "${WORK_DIR}/b"
  KSTATUS="$(call PUT "$K/smoke-big" "$KBIG" || true)"
  if [[ "$KSTATUS" == 413 && -s "${WORK_DIR}/b" ]]; then break; fi
done
check "PUT 2,097,153-byte upload status" 413 "$KSTATUS"
check "PUT 2,097,153-byte upload code" PAYLOAD_TOO_LARGE "$(js 'b.code')"
check "PUT 2,097,153-byte upload Cache-Control" no-store "$(header Cache-Control)"
err_call "GET smoke-big after the 413" 404 NOT_FOUND GET "$K/smoke-big"
KMID="${WORK_DIR}/k-mid.json"
node -e 'const head = "{\"schema_version\":1,\"release_id\":\"smoke-mid\"}"; process.stdout.write(head + " ".repeat(1572864 - head.length));' >"$KMID"
ok_call "PUT 1.5 MB upload smoke-mid" 201 PUT "$K/smoke-mid" "$KMID"
K70="${WORK_DIR}/k-70kb.json"
node -e 'process.stdout.write("{\"revision\":2,\"pad\":\"" + "a".repeat(70 * 1024) + "\"}");' >"$K70"
err_call "POST 70 KB submit body" 413 PAYLOAD_TOO_LARGE POST "$K/smoke-rel/submit" "$K70"
ok_call "POST submit smoke-rel" 200 POST "$K/smoke-rel/submit" "$(mk '({ revision: 2 })')"
check "submitted state" in_review "$(js 'b.state')"
check "submitted revision" 3 "$(js 'b.revision')"
err_call "POST confirmation with a 129-byte review_ref" 400 VALIDATION_FAILED POST "$K/smoke-rel/confirmations" "$(mk '({ revision: 3, review_ref: "a".repeat(129), groups: ["rules"] })')"
err_call "POST publish as admin" 403 FORBIDDEN POST "$K/smoke-rel/publish" "$(mk '({ revision: 3, active: { release_id: null, generation: 0 } })')"
err_call "POST rollback as admin" 403 FORBIDDEN POST "$K/smoke-rel/rollback" "$(mk '({ active: { release_id: null, generation: 0 } })')"
err_call "DELETE in_review smoke-rel" 409 CONFLICT DELETE "$K/smoke-rel?revision=3"
ok_call "POST reopen smoke-rel" 200 POST "$K/smoke-rel/reopen" "$(mk '({ revision: 3 })')"
check "reopened revision" 4 "$(js 'b.revision')"
ok_call "DELETE draft smoke-rel" 204 DELETE "$K/smoke-rel?revision=4"
check_empty "DELETE release has an empty body"
ok_call "DELETE draft smoke-mid" 204 DELETE "$K/smoke-mid?revision=1"
ok_call "GET releases after the deletes" 200 GET "$K"
check "no smoke release is left" false "$(js 'b.releases.some(r => r.release_id.startsWith("smoke-"))')"

echo "== stop the admin Worker and check the audit rows in D1"
stop_dev "$ADMIN_PID" "$ADMIN_PORT"
ADMIN_PID=""
cat >"${WORK_DIR}/expected-audit.txt" <<AUDIT
master_data.card.update|the-fool|
master_data.daily_card.update|the-fool|
master_data.card_art.update|the-fool|
master_data.category.update|work|
master_data.situation.update|current_job|
master_data.suggestion.update|love-1|
master_data.position.update|past|
master_data.love_status.update|single|
master_data.daily_metadata.update|1|
master_data.card.update|the-fool|keyword
master_data.position.create|smoke_pos|*
master_data.position.update|smoke_pos|label
master_data.position.delete|smoke_pos|*
master_data.category.create|smoke_cat|*
master_data.category.delete|smoke_cat|*
master_data.situation.create|smoke_sit|*
master_data.situation.update|smoke_sit|label
master_data.situation.update|smoke_sit|category
master_data.situation.create|smoke_sit2|*
master_data.situation.delete|smoke_sit2|*
master_data.suggestion.create|${SUG_ID}|*
master_data.suggestion.update|${SUG_ID}|text
master_data.suggestion.update|${SUG_ID}|category
master_data.suggestion.create|${SUG2_ID}|*
master_data.suggestion.delete|${SUG2_ID}|*
master_data.love_status.create|smoke_status|*
master_data.love_status.update|smoke_status|reading_label
master_data.love_status.create|smoke_tmp|*
master_data.love_status.delete|smoke_tmp|*
master_data.card.create|smoke-card|*
master_data.card.delete|smoke-card|*
master_data.card_art.create|smoke-card|*
master_data.card_art.update|smoke-card|bytes
master_data.card_art.delete|smoke-card|*
master_data.daily_card.create|smoke-card|*
master_data.daily_card.update|smoke-card|content.theme
master_data.daily_card.delete|smoke-card|*
master_data.daily_metadata.update|1|auto_fallback_to_general_or_spread,scope,status
AUDIT
LC_ALL=C sort "${WORK_DIR}/expected-audit.txt" >"${WORK_DIR}/expected-audit.sorted"
AUDIT_SQL="SELECT event_type, target_id, metadata_json FROM audit_events WHERE actor_user_id = '${ACTOR_ID}' AND substr(event_type, 1, 12) = 'master_data.'"
d1_query "$AUDIT_SQL" >"${WORK_DIR}/audit-rows.json"
node -e '
const rows = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
const lines = rows.map((r) => {
  const meta = JSON.parse(r.metadata_json);
  const action = r.event_type.split(".")[2];
  const entity = r.event_type.split(".")[1];
  if (meta.entity !== entity || meta.key !== r.target_id || meta.action !== action) return "BAD-METADATA|" + r.event_type + "|" + r.target_id;
  if (r.metadata_json.includes("Smoke ")) return "VALUE-LEAK|" + r.event_type + "|" + r.target_id;
  const fields = action === "update" ? meta.changed_fields.slice().sort().join(",") : "*";
  return r.event_type + "|" + r.target_id + "|" + fields;
});
console.log(lines.join("\n"));
' "${WORK_DIR}/audit-rows.json" | LC_ALL=C sort >"${WORK_DIR}/actual-audit.sorted"
if diff "${WORK_DIR}/expected-audit.sorted" "${WORK_DIR}/actual-audit.sorted" >"${WORK_DIR}/audit.diff"; then
  ok "audit rows: 38 rows, one per successful write, none for rejected requests, names only"
else
  fail "audit rows differ (< expected, > actual):"
  cat "${WORK_DIR}/audit.diff"
fi
stray="$(d1_query "SELECT COUNT(*) AS n FROM audit_events WHERE substr(event_type, 1, 12) = 'master_data.' AND created_at >= ${START_SECS} AND (actor_user_id IS NULL OR actor_user_id <> '${ACTOR_ID}')" | node -e 'console.log(JSON.parse(require("fs").readFileSync(0, "utf8"))[0].n)')"
check "no master-data audit rows from another actor" 0 "$stray"

echo "== knowledge release audit rows: one per successful write, names only"
d1_query "SELECT event_type, target_id, metadata_json FROM audit_events WHERE actor_user_id = '${ACTOR_ID}' AND substr(event_type, 1, 18) = 'knowledge.release.' ORDER BY rowid" >"${WORK_DIR}/k-audit.json"
check "knowledge audit actions in order" "upload,upload,upload,submit,reopen,delete,delete" "$(node -e 'const rows = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(rows.map((r) => r.event_type.split(".")[2]).join(","));' "${WORK_DIR}/k-audit.json")"
check "knowledge audit metadata holds no release content" false "$(node -e 'const rows = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(rows.some((r) => r.metadata_json.includes("schema_version")));' "${WORK_DIR}/k-audit.json")"

echo "== client Worker on the same state: public GETs show the admin changes"
echo "info  Workers Cache is not exercised by wrangler dev, so the changes show at once here. On staging and prod the public GETs lag by up to 10 minutes (D05)."
(cd client && exec npx wrangler dev --ip 127.0.0.1 --port "$CLIENT_PORT" --persist-to "$STATE_DIR") >"${WORK_DIR}/client-dev.log" 2>&1 &
CLIENT_PID=$!
wait_ready "${CLIENT}/v1/card-art" "$CLIENT_PID" "${WORK_DIR}/client-dev.log"

pub_get() { curl -s --max-time 60 -D "${WORK_DIR}/h" -o "${WORK_DIR}/b" -w '%{http_code}' "${CLIENT}$1"; }
TODAY_END="$(TZ=Asia/Bangkok date +%F)"

check "public cards status" 200 "$(pub_get /v1/cards)"
check "public cards Cache-Control" "$PUBLIC_CACHE" "$(header Cache-Control)"
check "public cards count" 78 "$(js 'b.length')"
check "public the-fool keyword shows the admin write" "Smoke keyword" "$(js 'b.find(c => c.id === "the-fool").keyword')"
check "public cards carry smoke_status null" true "$(js 'b.every(c => c.meanings.smoke_status === null)')"
check "public daily status" 200 "$(pub_get /v1/daily-cards)"
check "public daily Cache-Control" "$PUBLIC_CACHE" "$(header Cache-Control)"
check "public daily status field shows the metadata write" smoke_reviewed "$(js 'b.status')"
check_any "public daily version date" "$(js 'b.version')" "daily-v1-draft-${TODAY_START}" "daily-v1-draft-${TODAY_END}"
check "public daily count" 78 "$(js 'b.cards.length')"
check "public daily lists smoke_status" true "$(js 'b.love_statuses.some(s => s.key === "smoke_status")')"
check "public card-art status" 200 "$(pub_get /v1/card-art)"
check "public card-art count" 74 "$(js 'b.cards.length')"
check "public reading-config status" 200 "$(pub_get /v1/reading-config)"
check "public reading-config Cache-Control" "$PUBLIC_CACHE" "$(header Cache-Control)"
check "public smoke_cat is gone" false "$(js 'b.categories.some(c => c.key === "smoke_cat")')"
check "public uncategorized situation" true "$(js 'b.uncategorized_situations.some(s => s.key === "smoke_sit")')"
check "public uncategorized suggestion" true "$(js "b.uncategorized_suggestions.some(s => s.id === \"${SUG_ID}\")")"
check "public love statuses include smoke_status" true "$(js 'b.love_statuses.some(s => s.key === "smoke_status")')"
check "public love situations include smoke_status" true "$(js 'b.situations.love.some(s => s.key === "smoke_status")')"
check "public positions count (smoke_pos deleted)" 3 "$(js 'b.positions.length')"
stop_dev "$CLIENT_PID" "$CLIENT_PORT"
CLIENT_PID=""

echo
if ((FAILS > 0)); then
  echo "smoke-admin-local: ${FAILS} check(s) failed"
  exit $((FAILS > 125 ? 125 : FAILS))
fi
echo "smoke-admin-local: all checks passed"
