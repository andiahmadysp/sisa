-- Append-only migration: indexes for auth/session pruning and integer server_seq counter.
CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions(expires_at);
CREATE INDEX IF NOT EXISTS idx_login_attempts_updated_at ON login_attempts(updated_at);

CREATE TABLE IF NOT EXISTS sync_seq (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  value INTEGER NOT NULL
);

INSERT OR IGNORE INTO sync_seq (id, value)
SELECT 1, COALESCE(CAST(value AS INTEGER), 0) FROM sync_meta WHERE key = 'server_seq';

INSERT OR IGNORE INTO sync_seq (id, value) VALUES (1, 0);
