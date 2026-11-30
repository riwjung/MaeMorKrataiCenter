#!/usr/bin/env bash
# Local end-to-end run of frontend-admin against the real admin Worker on local D1.
# Snapshots backend/admin/.wrangler/state, creates a throwaway owner, starts the admin Worker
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
[[ -d "$SNAP_DIR" ]] && { echo "a previous run did not finish; restore with: rm -rf '$STATE_DIR' && cp -R '$SNAP_DIR' '$STATE_DIR' && rm -rf '$WORK_DIR'"; exit 2; }
for url in "$API/" "$APP/"; do
  if curl -s -o /dev/null --max-time 1 "$url"; then echo "$url is already in use"; exit 2; fi
done
unset PASSWORD_PEPPER KEY_ENCRYPTION_KEY

d1() { (cd "${BACKEND_DIR}/admin" && npx wrangler d1 execute DB --local --json --command "$1" 2>/dev/null) | node -e 'const j=JSON.parse(require("fs").readFileSync(0,"utf8"));console.log(JSON.stringify(j[0].results))'; }

ADMIN_PID=""; WEB_PID=""
cleanup() {
  set +e
  [[ -n "$WEB_PID" ]] && kill "$WEB_PID" 2>/dev/null
  [[ -n "$ADMIN_PID" ]] && { kill "$ADMIN_PID" 2>/dev/null; pkill -f "wrangler dev --ip 127.0.0.1 --port 8787" 2>/dev/null; }
  sleep 1
  if [[ -d "$SNAP_DIR" ]]; then
    rm -rf "$STATE_DIR" && cp -R "$SNAP_DIR" "$STATE_DIR" && rm -rf "$WORK_DIR" && echo "restore: local D1 is back to the state before the run"
  fi
}
trap cleanup EXIT

echo "== migrate and seed local D1, then snapshot"
(cd "$BACKEND_DIR" && make -s migrate-local >/dev/null && make -s seed-local >/dev/null)
mkdir -p "$WORK_DIR"
cp -R "$STATE_DIR" "$SNAP_DIR"

E2E_EMAIL="fa-e2e-$(node -e 'process.stdout.write(require("crypto").randomBytes(4).toString("hex"))')@example.test"
E2E_PASSWORD="$(node -e 'process.stdout.write(require("crypto").randomBytes(18).toString("base64url"))')"
echo "== create throwaway owner ${E2E_EMAIL} (random password, never printed)"
(cd "$BACKEND_DIR" && printf '%s\n' "$E2E_PASSWORD" | make -s create-user EMAIL="$E2E_EMAIL" ROLE=owner ENV=dev >/dev/null)
BEFORE="$(d1 "SELECT COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%'")"

echo "== start admin Worker ${API} and static app ${APP}"
(cd "${BACKEND_DIR}/admin" && exec npx wrangler dev --ip 127.0.0.1 --port 8787) >"${WORK_DIR}/admin-dev.log" 2>&1 &
ADMIN_PID=$!
PORT=3000 node "${FA_DIR}/scripts/serve-out.mjs" >"${WORK_DIR}/web.log" 2>&1 &
WEB_PID=$!
for _ in $(seq 1 180); do curl -s -o /dev/null "$API/.well-known/jwks.json" && break; sleep 1; done
curl -s -o /dev/null "$API/.well-known/jwks.json" || { echo "admin Worker did not start"; tail -30 "${WORK_DIR}/admin-dev.log"; exit 1; }

echo "== browser run"
set +e
APP_URL="$APP" E2E_EMAIL="$E2E_EMAIL" E2E_PASSWORD="$E2E_PASSWORD" SHOT_DIR="${SHOT_DIR:-}" node "${FA_DIR}/scripts/e2e-local.mjs"
STATUS=$?
set -e
AFTER="$(d1 "SELECT COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%'")"
echo "audit rows (master_data.*): before ${BEFORE} after ${AFTER}"
d1 "SELECT event_type, COUNT(*) AS n FROM audit_events WHERE event_type LIKE 'master_data.%' GROUP BY event_type ORDER BY event_type"
exit $STATUS
