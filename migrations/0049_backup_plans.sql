-- Server backup plans (admin): one schedule for many subscriptions and the panel itself, with
-- run history; Google Drive parent folders chosen with the Google Picker.
-- docs/backup-plans.md, docs/backups-google-drive.md
CREATE TABLE backup_plans (
    id              BIGSERIAL PRIMARY KEY,
    name            TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    enabled         BOOLEAN NOT NULL DEFAULT true,
    -- NULL = the built-in local storage. Admin destinations only.
    destination_id  BIGINT REFERENCES backup_destinations(id) ON DELETE RESTRICT,
    -- hours (every `every_hours` hours at `minute`) | times (each of `times`, "HH:MM") |
    -- daily | weekly | monthly (at hour:minute). All UTC.
    frequency       TEXT NOT NULL CHECK (frequency IN ('hours', 'times', 'daily', 'weekly', 'monthly')),
    every_hours     INTEGER NOT NULL DEFAULT 24 CHECK (every_hours IN (1, 2, 3, 4, 6, 8, 12, 24)),
    times           JSONB NOT NULL DEFAULT '[]',
    hour            INTEGER NOT NULL DEFAULT 3 CHECK (hour BETWEEN 0 AND 23),
    minute          INTEGER NOT NULL DEFAULT 0 CHECK (minute BETWEEN 0 AND 59),
    weekday         INTEGER NOT NULL DEFAULT 1 CHECK (weekday BETWEEN 1 AND 7),
    day_of_month    INTEGER NOT NULL DEFAULT 1 CHECK (day_of_month BETWEEN 1 AND 28),
    mode            TEXT NOT NULL DEFAULT 'incremental' CHECK (mode IN ('incremental', 'archive')),
    keep_last       INTEGER NOT NULL DEFAULT 0 CHECK (keep_last BETWEEN 0 AND 1000),
    keep_daily      INTEGER NOT NULL DEFAULT 7 CHECK (keep_daily BETWEEN 0 AND 365),
    keep_weekly     INTEGER NOT NULL DEFAULT 4 CHECK (keep_weekly BETWEEN 0 AND 520),
    keep_monthly    INTEGER NOT NULL DEFAULT 0 CHECK (keep_monthly BETWEEN 0 AND 120),
    -- The panel itself (database, /etc/metrial, certificates): disaster recovery.
    include_panel   BOOLEAN NOT NULL DEFAULT true,
    -- all (new subscriptions included) | except (all but the listed) | only (the listed) | none.
    subscriptions   TEXT NOT NULL DEFAULT 'all' CHECK (subscriptions IN ('all', 'except', 'only', 'none')),
    include_files     BOOLEAN NOT NULL DEFAULT true,
    include_databases BOOLEAN NOT NULL DEFAULT true,
    include_mail      BOOLEAN NOT NULL DEFAULT true,
    excludes        JSONB NOT NULL DEFAULT '["logs",".cache","httpdocs/cache","repo/node_modules"]',
    -- Items backed up at the same time (1 = one after another).
    concurrency     INTEGER NOT NULL DEFAULT 1 CHECK (concurrency BETWEEN 1 AND 4),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX backup_plans_name ON backup_plans (lower(name));

-- Per-subscription choices of a plan: `listed` = in the except/only list; the include_* columns
-- narrow what the plan backs up of that subscription (e.g. no mail for X). Gone with the
-- subscription.
CREATE TABLE backup_plan_subscriptions (
    plan_id         BIGINT NOT NULL REFERENCES backup_plans(id) ON DELETE CASCADE,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    listed          BOOLEAN NOT NULL DEFAULT false,
    include_files     BOOLEAN NOT NULL DEFAULT true,
    include_databases BOOLEAN NOT NULL DEFAULT true,
    include_mail      BOOLEAN NOT NULL DEFAULT true,
    PRIMARY KEY (plan_id, subscription_id)
);

-- One run of a plan: scheduled (one per slot, claimed by the insert) or manual.
CREATE TABLE backup_plan_runs (
    id              BIGSERIAL PRIMARY KEY,
    plan_id         BIGINT NOT NULL REFERENCES backup_plans(id) ON DELETE CASCADE,
    trigger         TEXT NOT NULL CHECK (trigger IN ('schedule', 'manual')),
    slot            TEXT,
    status          TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'partial', 'failed', 'skipped')),
    items_total     INTEGER NOT NULL DEFAULT 0,
    items_failed    INTEGER NOT NULL DEFAULT 0,
    size_bytes      BIGINT NOT NULL DEFAULT 0,
    uploaded_bytes  BIGINT NOT NULL DEFAULT 0,
    error           TEXT,
    started_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at     TIMESTAMPTZ
);
CREATE UNIQUE INDEX backup_plan_runs_slot ON backup_plan_runs (plan_id, slot) WHERE slot IS NOT NULL;
CREATE UNIQUE INDEX backup_plan_runs_one_running ON backup_plan_runs (plan_id) WHERE status = 'running';
CREATE INDEX backup_plan_runs_plan ON backup_plan_runs (plan_id, id DESC);

-- What one run did per item: the panel or a subscription.
CREATE TABLE backup_plan_run_items (
    id              BIGSERIAL PRIMARY KEY,
    run_id          BIGINT NOT NULL REFERENCES backup_plan_runs(id) ON DELETE CASCADE,
    kind            TEXT NOT NULL CHECK (kind IN ('panel', 'subscription')),
    subscription_id BIGINT,
    label           TEXT NOT NULL,
    backup_id       BIGINT REFERENCES backups(id) ON DELETE SET NULL,
    status          TEXT NOT NULL CHECK (status IN ('pending', 'running', 'succeeded', 'failed')),
    size_bytes      BIGINT NOT NULL DEFAULT 0,
    uploaded_bytes  BIGINT NOT NULL DEFAULT 0,
    error           TEXT,
    started_at      TIMESTAMPTZ,
    finished_at     TIMESTAMPTZ
);
CREATE INDEX backup_plan_run_items_run ON backup_plan_run_items (run_id, id);

-- Which plan made a backup: retention of a plan touches only its own runs, and a subscription's
-- own schedule leaves plan backups alone. Panel snapshots are `backups` rows with
-- subscription_id 0 (repository `<server>/metrial-panel/repo`, password in backup_repos).
ALTER TABLE backups ADD COLUMN plan_id BIGINT REFERENCES backup_plans(id) ON DELETE SET NULL;
CREATE INDEX backups_plan ON backups (plan_id) WHERE plan_id IS NOT NULL;

-- The global default schedule (scope 0) becomes a plan: what it did (every subscription without
-- its own schedule) is "all except the subscriptions with their own schedule". Scope 0 stays as
-- the form defaults of a subscription's own schedule, never enabled again.
INSERT INTO backup_plans (name, enabled, destination_id, frequency, every_hours, hour, minute, weekday,
                          day_of_month, mode, keep_last, keep_daily, keep_weekly, keep_monthly,
                          include_panel, subscriptions, include_files, include_databases, include_mail, excludes)
SELECT 'Default schedule', true, s.destination_id,
       CASE s.frequency WHEN 'hourly' THEN 'hours' ELSE s.frequency END,
       CASE s.frequency WHEN 'hourly' THEN 1 ELSE 24 END,
       s.hour, s.minute, s.weekday, s.day_of_month, s.mode,
       s.keep_last, s.keep_daily, LEAST(s.keep_weekly, 520), s.keep_monthly,
       false, 'except', s.include_files, s.include_databases, s.include_mail, s.excludes
FROM backup_schedules s WHERE s.scope = 0 AND s.enabled;
INSERT INTO backup_plan_subscriptions (plan_id, subscription_id, listed)
SELECT p.id, s.scope, true
FROM backup_plans p, backup_schedules s
WHERE p.name = 'Default schedule' AND s.scope > 0 AND EXISTS (SELECT 1 FROM subscriptions x WHERE x.id = s.scope);
-- The default's retention covered the backups of those subscriptions on its destination.
UPDATE backups b SET plan_id = p.id
FROM backup_plans p
WHERE p.name = 'Default schedule'
  AND b.destination_id IS NOT DISTINCT FROM coalesce(p.destination_id, (SELECT id FROM backup_destinations WHERE builtin))
  AND NOT EXISTS (SELECT 1 FROM backup_schedules s WHERE s.scope = b.subscription_id);
UPDATE backup_schedules SET enabled = false WHERE scope = 0;

-- Google Drive: the folder backups go into. `folder_id` = a folder the user picked with the
-- Google Picker (the app may use it with drive.file); `folder` is then the path below it. NULL =
-- `folder` below My Drive's root (as before).
ALTER TABLE backup_destinations ADD COLUMN folder_id TEXT, ADD COLUMN folder_name TEXT;

-- Where each repository and remote archive lives (Drive: the parent folder id and path at the
-- time it was made), so a destination's folder can change without losing older backups.
ALTER TABLE backup_repos ADD COLUMN folder_id TEXT, ADD COLUMN folder TEXT;
UPDATE backup_repos r SET folder = d.folder FROM backup_destinations d WHERE d.id = r.destination_id AND d.kind = 'gdrive';
ALTER TABLE backups ADD COLUMN folder_id TEXT, ADD COLUMN folder TEXT;
UPDATE backups b SET folder = d.folder FROM backup_destinations d WHERE d.id = b.destination_id AND d.kind = 'gdrive';
