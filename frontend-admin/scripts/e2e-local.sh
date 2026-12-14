#!/usr/bin/env bash
# Local end-to-end run of frontend-admin against the real admin Worker on local D1.
# Sets aside backend/admin/.wrangler/state, creates throwaway owner and admin accounts, starts the Worker
# (127.0.0.1:8787) and a static server for out/ (127.0.0.1:3000, an allowed dev origin), runs
# scripts/e2e-local.mjs in Chrome, counts the audit rows, then restores the snapshot.
# Never touches staging or prod. Build first: npm run build (default API URL is the local Worker).
set -euo pipefail

FA_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BACKEND_DIR="$(cd "${FA_DIR}/../backend" && pwd)"
STATE_DIR="${BACKEND_DIR}/admin/.wrangler/state"
WORK_DIR="${BACKEND_DIR}/target/tmp/fa-e2e"
SNAP_DIR="${WORK_DIR}/state-snapshot"
API=http://127.0.0.1:8787
APP=http://127.0.0.1:3000

[[ -f "${FA_DIR}/out/index.html" ]] || { echo "run npm run build first"; exit 2; }
for url in "$API/" "$APP/"; do
  if curl -s -o /dev/null --max-time 1 "$url"; then echo "$url is already in use"; exit 2; fi
done
unset PASSWORD_PEPPER KEY_ENCRYPTION_KEY
export WRANGLER_SEND_METRICS=false
mkdir -p "$(dirname "$WORK_DIR")"
mkdir "$WORK_DIR" || { echo "a previous run did not finish; check $WORK_DIR before running again"; exit 2; }

d1() { (cd "${BACKEND_DIR}/admin" && npx wrangler d1 execute DB --local --json --command "$1" 2>/dev/null) | node -e 'const j=JSON.parse(require("fs").readFileSync(0,"utf8"));console.log(JSON.stringify(j[0].results))'; }

ADMIN_PID=""; WEB_PID=""; USING_TEST_STATE=false
cleanup() {
  set +e
  if [[ -n "$WEB_PID" ]]; then kill "$WEB_PID" 2>/dev/null; wait "$WEB_PID" 2>/dev/null; fi
  if [[ -n "$ADMIN_PID" ]]; then kill "$ADMIN_PID" 2>/dev/null; wait "$ADMIN_PID" 2>/dev/null; fi
  if [[ "$USING_TEST_STATE" == true || -d "$SNAP_DIR" ]]; then
    rm -rf "$STATE_DIR" || return 1
  fi
  if [[ -d "$SNAP_DIR" ]]; then
    mv "$SNAP_DIR" "$STATE_DIR" || return 1
  fi
  rm -rf "$WORK_DIR"
  echo "restore: local D1 is back to the state before the run"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

echo "== set aside the existing local D1 and seed a fresh test database"
if [[ -d "$STATE_DIR" ]]; then mv "$STATE_DIR" "$SNAP_DIR"; fi
USING_TEST_STATE=true
(cd "$BACKEND_DIR" && make -s migrate-local >/dev/null && make -s seed-local >/dev/null)

E2E_EMAIL="fa-e2e-$(node -e 'process.stdout.write(require("crypto").randomBytes(4).toString("hex"))')@example.test"
E2E_PASSWORD="$(node -e 'process.stdout.write(require("crypto").randomBytes(18).toString("base64url"))')"
echo "== create throwaway owner ${E2E_EMAIL} (random password, never printed)"
(cd "$BACKEND_DIR" && printf '%s\n' "$E2E_PASSWORD" | make -s create-user EMAIL="$E2E_EMAIL" ROLE=owner ENV=dev >/dev/null)
E2E_ADMIN_EMAIL="admin-${E2E_EMAIL}"
E2E_ADMIN_PASSWORD="$(node -e 'process.stdout.write(require("crypto").randomBytes(18).toString("base64url"))')"
(cd "$BACKEND_DIR" && printf '%s\n' "$E2E_ADMIN_PASSWORD" | make -s create-user EMAIL="$E2E_ADMIN_EMAIL" ROLE=admin ENV=dev >/dev/null)
BEFORE="$(d1 "SELECT COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%'")"

echo "== start admin Worker ${API} and static app ${APP}"
(cd "${BACKEND_DIR}/admin" && exec ./node_modules/.bin/wrangler dev --ip 127.0.0.1 --port 8787) >"${WORK_DIR}/admin-dev.log" 2>&1 &
ADMIN_PID=$!
PORT=3000 node "${FA_DIR}/scripts/serve-out.mjs" >"${WORK_DIR}/web.log" 2>&1 &
WEB_PID=$!
for _ in $(seq 1 180); do curl -s -o /dev/null "$API/.well-known/jwks.json" && break; sleep 1; done
curl -s -o /dev/null "$API/.well-known/jwks.json" || { echo "admin Worker did not start"; tail -30 "${WORK_DIR}/admin-dev.log"; exit 1; }

echo "== browser run"
set +e
APP_URL="$APP" E2E_EMAIL="$E2E_EMAIL" E2E_PASSWORD="$E2E_PASSWORD" E2E_ADMIN_EMAIL="$E2E_ADMIN_EMAIL" \
  E2E_ADMIN_PASSWORD="$E2E_ADMIN_PASSWORD" SHOT_DIR="${SHOT_DIR:-}" node "${FA_DIR}/scripts/e2e-local.mjs"
STATUS=$?
set -e
AFTER="$(d1 "SELECT COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%'")"
echo "audit rows (master_data.*): before ${BEFORE} after ${AFTER}"
d1 "SELECT event_type, COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%' GROUP BY event_type ORDER BY event_type"
d1 "SELECT event_type, COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'knowledge.release.%' GROUP BY event_type ORDER BY event_type"
exit $STATUS
