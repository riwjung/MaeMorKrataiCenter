# Battleground Debate Record

- **Plan**: `SPEC-002b-p4-daily-writes`
- **Task**: `03-write-response` (used by tasks 01, 02, 03)
- **Date**: 2026-11-27
- **Status**: RESOLVED
- **Contender note**: positions written by the Planner; no subagents were spawned.

## 1. The Conflict / Decision Point
A create or update returns the stored `DailyCardWrite`. The GET fills every current love-status key with `null` and computes `missing_fields`. The response should look the same as the GET item, so a client can reuse it.

## 2. Competing Options

### Option A: Build the record from the request body plus the love-status keys read before the write
The pre-read already returns the keys in daily order. A pure function fills missing keys with `null` and computes `missing_fields`.
- **Security (#1)**: No extra query. The response contains only what the admin sent plus key names.
- **Technical Debt (#2)**: The same pure function serves both adapters. A love status created between read and write is missing from the response, which is harmless.
- **Speed (#3)**: Fast, 0 extra statements.

### Option B: Re-read the entry after the batch
- **Security (#1)**: Shows the true stored row, including a racing writer's change.
- **Technical Debt (#2)**: Needs the full read SQL after the write and another statement, and breaks the "response is what the batch wrote" simplicity. Last-write-wins (D06) makes the extra truth little use.
- **Speed (#3)**: Slower, 1 to 2 more statements per write.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: Equal security, lower debt and fewer statements. The D1 tests assert the response equals a GET read of the same row for the sample entries.
