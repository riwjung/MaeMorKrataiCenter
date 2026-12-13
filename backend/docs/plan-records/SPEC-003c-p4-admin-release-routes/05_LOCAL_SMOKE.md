---
model: sonnet
effort: medium
reason: "Two exact insertions into an existing bash smoke script; the run needs local wrangler and careful reading of its output."
---

# Task 05: Extend the local admin smoke with the knowledge release routes

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation.
  4. Never revert, stash, clean or reformat files outside this task's list.

Paths are relative to `backend/`. Local only: the script never uses the remote flag of wrangler, restores the snapshot it takes, and stops every Worker it starts (code-standards, smoke rules). Do not add a Makefile target: `make smoke-admin-local` already runs this script.

## 1. Action Items
- [ ] Insert the knowledge block (section 3.1) into `scripts/smoke-admin-master-data.sh`.
- [ ] Insert the knowledge audit check (section 3.2).
- [ ] Update the header comment (section 3.3).
- [ ] `bash -n`, `shellcheck` (if installed), then run `make smoke-admin-local`.

## 2. Harness
None. The block reuses the script's helpers: `ok_call`, `err_call`, `check`, `check_empty`, `js`, `mk`, `d1_query`, `WORK_DIR`, `ACTOR_ID`.

## 3. Changes

### 3.1 Insert before the line `echo "== stop the admin Worker and check the audit rows in D1"`
The block runs while the admin Worker is still up, with the throwaway `admin` user's token. It exercises the 2 MiB upload cap, the 64 KiB cap on another release route, revision conflicts, review states, the 129-byte review reference, owner-only publication and rollback, and draft deletion. It leaves no release behind. Seven writes succeed: three uploads, submit, reopen, two deletes.

```bash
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
err_call "PUT 2,097,153-byte upload" 413 PAYLOAD_TOO_LARGE PUT "$K/smoke-big" "$KBIG"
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

```

### 3.2 Insert before the line `echo "== client Worker on the same state: public GETs show the admin changes"`
The admin Worker is stopped at this point (the existing audit section stopped it), so `d1_query` reads the local state directly.

```bash
echo "== knowledge release audit rows: one per successful write, names only"
d1_query "SELECT event_type, target_id, metadata_json FROM audit_events WHERE actor_user_id = '${ACTOR_ID}' AND substr(event_type, 1, 18) = 'knowledge.release.' ORDER BY rowid" >"${WORK_DIR}/k-audit.json"
check "knowledge audit actions in order" "upload,upload,upload,submit,reopen,delete,delete" "$(node -e 'const rows = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(rows.map((r) => r.event_type.split(".")[2]).join(","));' "${WORK_DIR}/k-audit.json")"
check "knowledge audit metadata holds no release content" false "$(node -e 'const rows = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log(rows.some((r) => r.metadata_json.includes("schema_version")));' "${WORK_DIR}/k-audit.json")"

```

### 3.3 Header comment
Replace the line

```bash
# with curl. It then runs the client Worker on the same state and checks that the public GETs show the changes.
```

with

```bash
# with curl, then the SPEC-003c knowledge release routes (upload cap, revisions, review states, owner-only
# publication, audit rows). It then runs the client Worker on the same state and checks that the public GETs show the changes.
```

## 4. Red
Not applicable as a unit test; the red evidence is that, before tasks 01 and 03, these calls answer 404. No separate red run.

## 5. Implementation
Sections 3.1 to 3.3 are the whole change.

## 6. Green + Standards Check

```bash
cd backend && bash -n scripts/smoke-admin-master-data.sh && echo syntax-ok
command -v shellcheck >/dev/null && shellcheck scripts/smoke-admin-master-data.sh || echo "shellcheck not installed"
make smoke-admin-local 2>&1 | tail -40
```

Expected: `syntax-ok`; shellcheck reports nothing new for the inserted lines; the smoke ends with `smoke-admin-local: all checks passed`, including every `knowledge` line above and `restore: local D1 matches the seeded state taken before the run`. Prerequisites are those of the existing smoke (`admin/.dev.vars` with `PASSWORD_PEPPER`, node, npx, free ports 8789 and 8788). If the ports are busy, set `SMOKE_ADMIN_PORT` and `SMOKE_PORT`. If `make smoke-admin-local` cannot run in the executor's environment, report that instead of claiming green; the host tests of tasks 03 and 04 remain the required evidence.
