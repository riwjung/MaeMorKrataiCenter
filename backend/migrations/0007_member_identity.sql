CREATE TABLE IF NOT EXISTS members (
  id TEXT PRIMARY KEY NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('line','google')),
  subject TEXT NOT NULL,
  display_name TEXT NOT NULL,
  revoked_at INTEGER,
  UNIQUE(provider, subject)
);
CREATE TABLE IF NOT EXISTS member_sessions (
  digest TEXT PRIMARY KEY NOT NULL,
  member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS member_session_expiry ON member_sessions(expires_at);
CREATE INDEX IF NOT EXISTS member_session_owner ON member_sessions(member_id);
CREATE TABLE IF NOT EXISTS member_flows (
  browser_digest TEXT PRIMARY KEY NOT NULL,
  state_digest TEXT NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('line','google')),
  nonce TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS member_flow_expiry ON member_flows(expires_at);
