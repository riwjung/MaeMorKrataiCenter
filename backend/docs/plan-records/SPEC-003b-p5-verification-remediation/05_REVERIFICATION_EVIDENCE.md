---
model: sonnet
effort: medium
---

# Verify scheduled catch-up in the local Worker

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Use the Task 04 Worker with its existing loopback toolchain. This task adds evidence to the existing integration smoke and leaves runtime files intact.

## Red

Run `rg -q '^def seed_cleanup_cohort\(' scripts/smoke-reading-local.py`. Expect status 1 before the fixture exists. The original implementation failure is recorded in V003B-01. The independent D1 regression in Task 01 exercises the cascades.

## Implementation

```diff
diff --git a/scripts/smoke-reading-local.py b/scripts/smoke-reading-local.py
--- a/scripts/smoke-reading-local.py
+++ b/scripts/smoke-reading-local.py
@@ -450,32 +450,203 @@
     return saved, proof, missing
 
 
-def exercise_after_restart(base, state, saved, proof, missing):
+def exercise_after_restart(base, state, saved, proof, missing, log_path):
     checked = partial(checked_request, base)
     reading_id = saved["id"]
     path = "/v1/readings/" + reading_id
     _, restored = checked("GET", path, (200,), bearer=proof)
     assert restored == saved
     assert all(marker not in json.dumps(restored) for marker in QUESTION_MARKERS)
-    with sqlite3.connect(local_db(state)) as db:
-        now = int(time.time())
+
+    database = local_db(state)
+    now = int(time.time())
+    with sqlite3.connect(database) as db:
+        fixture = load_cleanup_fixture(db, reading_id)
+        assert cleanup_counts(db) == (0, 0)
+        seed_cleanup_cohort(db, fixture, 0, 1, 0, now + 3600)
         db.execute("UPDATE reading_sessions SET started_at = ?, expires_at = ? WHERE reading_id = ?",
                    (now - 2592001, now - 1, reading_id))
     check_inaccessible(checked, path, proof, missing)
-    status, _, _ = request(base, "GET", "/__scheduled")
-    assert status == 200, status
-    wait_for_purge(state, reading_id)
-
-
-def wait_for_purge(state, reading_id):
-    with sqlite3.connect(local_db(state)) as db:
-        for _ in range(40):
-            if db.execute("SELECT 1 FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone() is None:
-                for table in ("reading_traces", "reading_stage_parts"):
-                    assert db.execute(f"SELECT 1 FROM {table} WHERE reading_id = ?", (reading_id,)).fetchone() is None
-                return
-            time.sleep(0.05)
-    raise AssertionError("Scheduled cleanup did not remove the expired reading")
+
+    # Simulate twelve five-minute ticks and 500 new expirations in each stream.
+    # The initial backlog forces saturation. A second-tick SQL fault follows one good batch.
+    next_reading = 1
+    next_pending = 0
+    remaining_readings, remaining_pending = 1, 0
+    for tick in range(12):
+        arriving = 500 * (tick + 1) // 12 - 500 * tick // 12
+        readings = arriving + (250 if tick == 0 else 0)
+        pending = arriving + (850 if tick == 0 else 0)
+        with sqlite3.connect(database) as db:
+            seed_cleanup_cohort(db, fixture, next_reading, readings, next_pending, now - 120, pending)
+            if tick == 1:
+                install_cleanup_fault(db)
+        next_reading += readings
+        next_pending += pending
+        remaining_readings += readings
+        remaining_pending += pending
+
+        if tick == 0:
+            expected_readings = ("saturated", 8, 200)
+            expected_pending = ("saturated", 8, 800)
+        else:
+            expected_readings = (
+                ("failed", 2, 25) if tick == 1
+                else ("drained", remaining_readings // 25 + 1, remaining_readings)
+            )
+            expected_pending = ("drained", remaining_pending // 100 + 1, remaining_pending)
+        expected = {
+            "cleanup_readings": expected_readings,
+            "cleanup_pending": expected_pending,
+        }
+        offset = len(cleanup_events(log_path))
+        status, _, _ = request(base, "GET", "/__scheduled")
+        assert status == 200, status
+        assert wait_for_cleanup_events(log_path, offset) == expected
+        remaining_readings -= expected_readings[2]
+        remaining_pending -= expected_pending[2]
+
+        with sqlite3.connect(database) as db:
+            assert cleanup_counts(db) == (remaining_readings, remaining_pending)
+            for table, parts_per_reading in (
+                ("reading_stage_parts", len(fixture[1])), ("reading_traces", len(fixture[2])),
+            ):
+                count = db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
+                assert count == (remaining_readings + 1) * parts_per_reading, table
+            if tick == 1:
+                assert db.execute("SELECT 1 FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone()
+                db.execute("DROP TRIGGER smoke_cleanup_fault")
+                db.execute("DROP TABLE smoke_cleanup_fault_target")
+        if tick == 1:
+            check_inaccessible(checked, path, proof, missing)
+
+    assert (next_reading - 251, next_pending - 850) == (500, 500)
+    assert (remaining_readings, remaining_pending) == (0, 0)
+    assert len(cleanup_events(log_path)) == 2 * 12
+
+    with sqlite3.connect(database) as db:
+        seed_cleanup_cohort(db, fixture, next_reading, 240, next_pending, now - 120, 900)
+    offset = len(cleanup_events(log_path))
+    with ThreadPoolExecutor(2) as workers:
+        statuses = list(workers.map(lambda _: request(base, "GET", "/__scheduled")[0], range(2)))
+    assert statuses == [200, 200]
+    deadline = time.monotonic() + 25
+    while time.monotonic() < deadline:
+        events = cleanup_events(log_path)[offset:]
+        if len(events) >= 4:
+            break
+        time.sleep(0.05)
+    assert len(events) == 4 and all(event["outcome"] != "failed" for event in events)
+    for name, expected in (("cleanup_readings", 240), ("cleanup_pending", 900)):
+        stream = [event for event in events if event["operation"] == name]
+        assert len(stream) == 2 and sum(event["removed"] for event in stream) == expected
+    with sqlite3.connect(database) as db:
+        assert cleanup_counts(db) == (0, 0)
+        for table, expected in (
+            ("reading_sessions", 1),
+            ("reading_stage_parts", len(fixture[1])),
+            ("reading_traces", len(fixture[2])),
+        ):
+            assert db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0] == expected
+
+    worker_log = log_path.read_text(errors="replace")
+    assert "SYNTHETIC-CLEANUP-PRIVATE-FAULT" not in worker_log and proof not in worker_log
+
+
+def load_cleanup_fixture(db, reading_id):
+    reading = db.execute(
+        "SELECT verifier, release_id, selection_json, baseline_json, expansion_json "
+        "FROM reading_sessions WHERE reading_id = ?", (reading_id,),
+    ).fetchone()
+    parts = db.execute(
+        "SELECT stage, part, text FROM reading_stage_parts WHERE reading_id = ?", (reading_id,),
+    ).fetchall()
+    traces = db.execute(
+        "SELECT stage, trace_json FROM reading_traces WHERE reading_id = ?", (reading_id,),
+    ).fetchall()
+    clearance = db.execute(
+        "SELECT verifier, source_json, policy_generation, release_id, release_generation, release_digest "
+        "FROM reading_clearances ORDER BY intake_id LIMIT 1"
+    ).fetchone()
+    assert reading is not None and clearance is not None
+    assert {part[0] for part in parts} == {1, 2} and len(traces) == 2
+    return reading, parts, traces, clearance
+
+
+def seed_cleanup_cohort(db, fixture, reading_offset, readings, pending_offset, expires, pending=0):
+    reading, parts, traces, clearance = fixture
+    pairs = [
+        (f"cleanup-reading-{i:05d}A", f"cleanup-intake-{i:06d}A")
+        for i in range(reading_offset, reading_offset + readings)
+    ]
+    db.executemany(
+        "INSERT INTO reading_sessions VALUES (?,?,?,?,?,?,?,?,?)",
+        [(*ids, *reading, expires - 2592000, expires) for ids in pairs],
+    )
+    db.executemany(
+        "INSERT INTO reading_stage_parts VALUES (?,?,?,?)",
+        [(reading_id, *part) for reading_id, _ in pairs for part in parts],
+    )
+    db.executemany(
+        "INSERT INTO reading_traces VALUES (?,?,?)",
+        [(reading_id, *trace) for reading_id, _ in pairs for trace in traces],
+    )
+    db.executemany(
+        "INSERT INTO reading_clearances VALUES (?,?,?,?,?,?,?,?,?)",
+        [(f"cleanup-pending-{i:05d}A", *clearance, expires - 600, expires)
+         for i in range(pending_offset, pending_offset + pending)],
+    )
+
+
+def install_cleanup_fault(db):
+    failed = db.execute(
+        "SELECT reading_id FROM reading_sessions WHERE expires_at <= unixepoch() "
+        "ORDER BY expires_at, reading_id LIMIT 1 OFFSET 25"
+    ).fetchone()
+    assert failed is not None
+    db.execute("CREATE TABLE smoke_cleanup_fault_target(reading_id TEXT)")
+    db.execute("INSERT INTO smoke_cleanup_fault_target VALUES (?)", failed)
+    db.execute(
+        "CREATE TRIGGER smoke_cleanup_fault BEFORE DELETE ON reading_sessions "
+        "WHEN OLD.reading_id = (SELECT reading_id FROM smoke_cleanup_fault_target) "
+        "BEGIN SELECT RAISE(ABORT, 'SYNTHETIC-CLEANUP-PRIVATE-FAULT'); END"
+    )
+
+
+def cleanup_counts(db):
+    return (
+        db.execute("SELECT COUNT(*) FROM reading_sessions WHERE expires_at <= unixepoch()").fetchone()[0],
+        db.execute("SELECT COUNT(*) FROM reading_clearances WHERE expires_at <= unixepoch()").fetchone()[0],
+    )
+
+
+def cleanup_events(log_path):
+    events = []
+    for line in log_path.read_text(errors="replace").splitlines():
+        if not line.startswith('{"operation":"cleanup_'):
+            continue
+        event = json.loads(line)
+        assert set(event) == {"operation", "outcome", "passes", "removed"}
+        assert event["operation"] in ("cleanup_readings", "cleanup_pending")
+        assert event["outcome"] in ("drained", "saturated", "failed")
+        batch_limit = 25 if event["operation"] == "cleanup_readings" else 100
+        assert type(event["passes"]) is int and 0 <= event["passes"] <= 8
+        assert type(event["removed"]) is int and 0 <= event["removed"] <= batch_limit * event["passes"]
+        events.append(event)
+    return events
+
+
+def wait_for_cleanup_events(log_path, offset):
+    deadline = time.monotonic() + 25
+    while time.monotonic() < deadline:
+        events = cleanup_events(log_path)[offset:]
+        if len(events) >= 2:
+            assert len(events) == 2
+            assert all(type(event[field]) is int for event in events for field in ("passes", "removed"))
+            return {event["operation"]: (event["outcome"], event["passes"], event["removed"]) for event in events}
+        time.sleep(0.05)
+    raise AssertionError("Expected a scheduled outcome for each cleanup stream")
+
 
 
 @contextmanager
@@ -567,7 +738,7 @@
                 expected_events = exercise_turnstile_boundary(base, state)
                 saved, proof, missing = exercise(base, state, activate_typed)
             with running_worker(wrangler, env, log_path) as base:
-                exercise_after_restart(base, state, saved, proof, missing)
+                exercise_after_restart(base, state, saved, proof, missing, log_path)
         finally:
             verify.shutdown()
             verify_thread.join(timeout=10)
```

## Green and standards

Run `cargo test --workspace --locked`, then run `make test-d1-reading` and `make smoke-reading-local` sequentially. Retention has one additional store test for 18 customer D1 tests total. The smoke must exercise recurring cohorts and the injected failed pass, with independent stream progress, recovery, expiry rejection, privacy and a final empty expired backlog. Submit two overlapping scheduled requests and check the per-stream batch bounds, summed committed counts, zero remaining expired rows and preserved live data. Run the standards in the overview.
