-- Archives outlive subscription removal, allowing disaster recovery.
CREATE TABLE backups (
 id BIGSERIAL PRIMARY KEY,
 subscription_id BIGINT NOT NULL,
 domain TEXT NOT NULL,
 status TEXT NOT NULL CHECK (status IN ('running','succeeded','failed')),
 target TEXT NOT NULL DEFAULT 'local',
 size_bytes BIGINT NOT NULL DEFAULT 0,
 manifest JSONB NOT NULL DEFAULT '{}',
 created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
 finished_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX backups_one_running ON backups(subscription_id) WHERE status = 'running';
CREATE TABLE backup_schedules (
 scope BIGINT PRIMARY KEY, -- 0 = global default
 enabled BOOLEAN NOT NULL DEFAULT false,
 target TEXT NOT NULL DEFAULT 'local' CHECK (target IN ('local','s3')),
 frequency TEXT NOT NULL DEFAULT 'daily' CHECK (frequency IN ('daily','weekly')),
 hour INTEGER NOT NULL DEFAULT 3 CHECK (hour BETWEEN 0 AND 23),
 minute INTEGER NOT NULL DEFAULT 0 CHECK (minute BETWEEN 0 AND 59),
 keep_daily INTEGER NOT NULL DEFAULT 7 CHECK (keep_daily BETWEEN 0 AND 365),
 keep_weekly INTEGER NOT NULL DEFAULT 4 CHECK (keep_weekly BETWEEN 0 AND 52),
 excludes JSONB NOT NULL DEFAULT '["logs",".cache","httpdocs/cache","repo/node_modules"]',
 last_slot TEXT
);
INSERT INTO backup_schedules(scope) VALUES (0);

CREATE TABLE backup_schedule_runs (
 subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
 slot TEXT NOT NULL,
 PRIMARY KEY(subscription_id,slot)
);
