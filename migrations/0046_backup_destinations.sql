-- Backup destinations (local folder, S3, Google Drive), owned by the admin (customer_id NULL) or a
-- customer; richer schedules; incremental snapshot repositories; Google OAuth states.
-- docs/backup-destinations.md
CREATE TABLE backup_destinations (
    id              BIGSERIAL PRIMARY KEY,
    name            TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    kind            TEXT NOT NULL CHECK (kind IN ('local', 's3', 'gdrive')),
    customer_id     BIGINT REFERENCES customers(id) ON DELETE CASCADE,
    -- Admin destinations only: customers may pick it for their own subscriptions.
    customer_access BOOLEAN NOT NULL DEFAULT false,
    builtin         BOOLEAN NOT NULL DEFAULT false,
    -- Non-secret location: local path, S3 prefix or the Drive folder name.
    folder          TEXT NOT NULL DEFAULT '',
    -- Encrypted JSON (`enc:v1:...`) with credentials and settings; empty for local.
    config          TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'needs_reconnect', 'error')),
    status_message  TEXT,
    -- The connected Google account (email), shown in the UI.
    account         TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX backup_destinations_name ON backup_destinations (coalesce(customer_id, 0), lower(name));
CREATE UNIQUE INDEX backup_destinations_one_builtin ON backup_destinations (builtin) WHERE builtin;
INSERT INTO backup_destinations (name, kind, customer_access, builtin) VALUES ('Local storage', 'local', true, true);

ALTER TABLE backup_schedules
    DROP CONSTRAINT IF EXISTS backup_schedules_frequency_check,
    -- `target` is legacy (the destination's kind); destination_id decides.
    DROP CONSTRAINT IF EXISTS backup_schedules_target_check,
    ADD CONSTRAINT backup_schedules_frequency_check CHECK (frequency IN ('hourly', 'daily', 'weekly', 'monthly')),
    -- NULL = the built-in local storage.
    ADD COLUMN destination_id BIGINT REFERENCES backup_destinations(id) ON DELETE RESTRICT,
    ADD COLUMN weekday INTEGER NOT NULL DEFAULT 1 CHECK (weekday BETWEEN 1 AND 7),
    ADD COLUMN day_of_month INTEGER NOT NULL DEFAULT 1 CHECK (day_of_month BETWEEN 1 AND 28),
    ADD COLUMN mode TEXT NOT NULL DEFAULT 'incremental' CHECK (mode IN ('incremental', 'archive')),
    ADD COLUMN include_files BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN include_databases BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN include_mail BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN keep_last INTEGER NOT NULL DEFAULT 0 CHECK (keep_last BETWEEN 0 AND 1000),
    ADD COLUMN keep_monthly INTEGER NOT NULL DEFAULT 0 CHECK (keep_monthly BETWEEN 0 AND 120);
-- Running schedules keep doing what they did (full archives, files + databases).
UPDATE backup_schedules SET mode = 'archive', include_mail = false WHERE enabled;

ALTER TABLE backup_schedule_runs ADD COLUMN created_at TIMESTAMPTZ NOT NULL DEFAULT now();

ALTER TABLE backups
    ADD COLUMN destination_id BIGINT REFERENCES backup_destinations(id) ON DELETE SET NULL,
    ADD COLUMN mode TEXT NOT NULL DEFAULT 'archive' CHECK (mode IN ('archive', 'incremental')),
    -- Snapshot id in the repository (incremental) or the object name (remote archive).
    ADD COLUMN snapshot TEXT,
    ADD COLUMN content JSONB NOT NULL DEFAULT '{"files":true,"databases":true,"mail":false}',
    ADD COLUMN stats JSONB NOT NULL DEFAULT '{}',
    ADD COLUMN error TEXT;
UPDATE backups SET destination_id = (SELECT id FROM backup_destinations WHERE builtin) WHERE target = 'local';

-- One incremental repository per destination and subscription; the password is encrypted.
-- No foreign key to subscriptions: repositories outlive the subscription, like archives.
CREATE TABLE backup_repos (
    destination_id  BIGINT NOT NULL REFERENCES backup_destinations(id) ON DELETE CASCADE,
    subscription_id BIGINT NOT NULL,
    location        TEXT NOT NULL,
    password        TEXT NOT NULL,
    -- Last garbage collection of unreferenced packs (at most daily after scheduled runs).
    pruned_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (destination_id, subscription_id)
);

-- A started Google Drive connection (single use, 10 minutes). `state_hash` = SHA-256 of the state.
CREATE TABLE backup_oauth_states (
    state_hash      TEXT PRIMARY KEY,
    actor           TEXT NOT NULL,
    customer_id     BIGINT REFERENCES customers(id) ON DELETE CASCADE,
    verifier        TEXT NOT NULL,
    request         JSONB NOT NULL DEFAULT '{}',
    code            TEXT,
    expires_at      TIMESTAMPTZ NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
