CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at_unix_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cleanup_operation_log (
  sequence INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_id TEXT NOT NULL,
  item_id TEXT NOT NULL,
  event TEXT NOT NULL,
  status TEXT NOT NULL,
  outcome_code TEXT,
  recorded_at_unix_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS cleanup_operation_log_plan_item
  ON cleanup_operation_log (plan_id, item_id, sequence);

CREATE TABLE IF NOT EXISTS cleanup_rescan_log (
  sequence INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_id TEXT NOT NULL,
  status TEXT NOT NULL,
  logical_bytes TEXT NOT NULL,
  allocated_bytes TEXT,
  elapsed_ms INTEGER NOT NULL,
  recorded_at_unix_ms INTEGER NOT NULL
);
