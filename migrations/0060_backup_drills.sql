-- Restore tests ("drills"): proof that a subscription's latest backup can be restored. A drill
-- reads the whole backup, restores its database dumps into throwaway databases and drops them.
-- docs/backups.md
CREATE TABLE backup_drills (
 id BIGSERIAL PRIMARY KEY,
 subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
 -- The backup that was tested. No foreign key: retention and removal delete backup rows, and the
 -- result of a test must outlive the backup it was made from.
 backup_id BIGINT,
 status TEXT NOT NULL CHECK (status IN ('running','ok','failed')),
 started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
 finished_at TIMESTAMPTZ,
 -- {mode, destination, chunks, files, bytes, mail_messages, databases: [{name, engine, tables}]}
 checked JSONB NOT NULL DEFAULT '{}',
 error TEXT
);
CREATE UNIQUE INDEX backup_drills_one_running ON backup_drills(subscription_id) WHERE status = 'running';
CREATE INDEX backup_drills_subscription ON backup_drills(subscription_id, id DESC);
