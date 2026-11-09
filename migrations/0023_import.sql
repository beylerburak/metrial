-- Importer: source servers (Plesk now, cPanel later) reached over SSH, the last discovery of
-- each, and import runs with their steps. See docs/import.md.
CREATE TABLE import_sources (
    id            BIGSERIAL PRIMARY KEY,
    kind          TEXT NOT NULL CHECK (kind IN ('plesk')),
    name          TEXT NOT NULL UNIQUE,
    host          TEXT NOT NULL,
    port          INTEGER NOT NULL DEFAULT 22 CHECK (port BETWEEN 1 AND 65535),
    username      TEXT NOT NULL DEFAULT 'root',
    -- Optional SSH jump host, `user@host[:port]`.
    jump          TEXT,
    -- OpenSSH private key, encrypted (`enc:v1:...`); never returned.
    private_key   TEXT NOT NULL,
    public_key    TEXT NOT NULL,
    -- known_hosts lines pinned on the first successful connection (trust on first use).
    known_hosts   TEXT NOT NULL DEFAULT '',
    -- Last discovery (list of subscriptions, no secrets) and when it ran.
    discovery     JSONB,
    discovered_at TIMESTAMPTZ,
    checked_at    TIMESTAMPTZ,
    last_error    TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE import_runs (
    id              BIGSERIAL PRIMARY KEY,
    source_id       BIGINT NOT NULL REFERENCES import_sources(id) ON DELETE CASCADE,
    -- The subscription on the source (its main domain).
    source_key      TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'done', 'failed', 'cancelled')),
    cancel_requested BOOLEAN NOT NULL DEFAULT false,
    options         JSONB NOT NULL DEFAULT '{}',
    -- The plan the run was started with (no secrets).
    plan            JSONB NOT NULL,
    customer_id     BIGINT REFERENCES customers(id) ON DELETE SET NULL,
    subscription_id BIGINT REFERENCES subscriptions(id) ON DELETE SET NULL,
    -- Cutover checklist and what was not migrated, filled at the end (no secrets).
    report          JSONB,
    error           TEXT,
    actor           TEXT NOT NULL,
    -- Written every few seconds by the process that runs it (the panel or a CLI); a run
    -- without a recent heartbeat died with its process.
    heartbeat_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at      TIMESTAMPTZ,
    finished_at     TIMESTAMPTZ
);
CREATE INDEX import_runs_source ON import_runs (source_id, source_key);
-- One unfinished run per source subscription.
CREATE UNIQUE INDEX import_runs_active ON import_runs (source_id, source_key)
    WHERE status IN ('queued', 'running');

CREATE TABLE import_steps (
    run_id      BIGINT NOT NULL REFERENCES import_runs(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    key         TEXT NOT NULL,
    label       TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'running', 'done', 'failed', 'skipped')),
    -- What the step created (ids), so a resumed run does not create it twice.
    state       JSONB NOT NULL DEFAULT '{}',
    log         TEXT NOT NULL DEFAULT '',
    error       TEXT,
    started_at  TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    PRIMARY KEY (run_id, key)
);
