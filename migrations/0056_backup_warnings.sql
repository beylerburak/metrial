-- A backup that left unreadable paths out (permission denied) still succeeds; the paths are
-- recorded as a warning on the backup and on the plan run item that made it.
-- docs/backups.md
ALTER TABLE backups ADD COLUMN warning TEXT;
ALTER TABLE backup_plan_run_items ADD COLUMN warning TEXT;
