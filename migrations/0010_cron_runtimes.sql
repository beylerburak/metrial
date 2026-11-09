-- Resource limits of a subscription's systemd slice (cron jobs and app services run in it).
-- 0 = unlimited.
ALTER TABLE plans ADD COLUMN cpu_percent INTEGER NOT NULL DEFAULT 100
    CHECK (cpu_percent BETWEEN 0 AND 6400);
ALTER TABLE plans ADD COLUMN memory_mb INTEGER NOT NULL DEFAULT 1024
    CHECK (memory_mb = 0 OR memory_mb BETWEEN 16 AND 1048576);
ALTER TABLE plans ADD COLUMN tasks_max INTEGER NOT NULL DEFAULT 512
    CHECK (tasks_max BETWEEN 0 AND 1000000);

-- Panel-managed scheduled jobs, run as the subscription user by a systemd timer.
CREATE TABLE cron_jobs (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    -- 5-field cron expression or @hourly/@daily/@weekly/@monthly/@yearly.
    schedule        TEXT NOT NULL,
    command         TEXT NOT NULL,
    timeout_secs    INTEGER NOT NULL DEFAULT 3600 CHECK (timeout_secs BETWEEN 1 AND 86400),
    enabled         BOOLEAN NOT NULL DEFAULT true,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX cron_jobs_subscription_idx ON cron_jobs (subscription_id, id);

-- What a domain runs. No row = `php` when the subscription has PHP, else `static`.
CREATE TABLE site_runtimes (
    domain_id         BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    runtime           TEXT NOT NULL CHECK (runtime IN ('static', 'php', 'node')),
    -- node: shell command and working directory (relative to the subscription home).
    command           TEXT NOT NULL DEFAULT 'npm start',
    workdir           TEXT NOT NULL DEFAULT 'httpdocs',
    -- [{"key": "NODE_ENV", "value": "production", "secret": false}, ...]
    env               JSONB NOT NULL DEFAULT '[]',
    -- Local port from the pool, unique on the server; set while the runtime is node.
    port              INTEGER UNIQUE CHECK (port BETWEEN 1024 AND 65535),
    -- Serve existing files from the docroot first, proxy the rest.
    static_fallback   BOOLEAN NOT NULL DEFAULT false,
    -- Restart the app after a successful git deployment.
    restart_on_deploy BOOLEAN NOT NULL DEFAULT true,
    -- Desired state: stop/start by hand; resume starts it only when set.
    running           BOOLEAN NOT NULL DEFAULT true,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (runtime <> 'node' OR port IS NOT NULL)
);
