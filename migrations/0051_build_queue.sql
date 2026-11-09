-- Builds in their own capped units and a server-wide, memory-aware build queue
-- (docs/git-deploy.md › Builds).

-- Per-site build settings and what the site's builds have needed so far.
CREATE TABLE site_builds (
    domain_id  BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    -- Memory cap of one build of the site (MiB); NULL = the server/plan default.
    memory_mb  INTEGER CHECK (memory_mb IS NULL OR memory_mb BETWEEN 256 AND 1048576),
    -- Learned peak of the site's builds (MiB): the scheduler's expectation for the next one.
    peak_mb    INTEGER CHECK (peak_mb IS NULL OR peak_mb > 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Builds that wait or run, of every panel process (the web panel and CLI runs share it).
-- A row lives while its owner process keeps `heartbeat_at` fresh; stale rows are dropped.
CREATE TABLE build_jobs (
    id              BIGSERIAL PRIMARY KEY,
    kind            TEXT NOT NULL CHECK (kind IN ('git', 'container')),
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    domain_id       BIGINT NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    deployment_id   BIGINT REFERENCES deployments(id) ON DELETE CASCADE,
    -- Sites of one repository (`git:<source id>`): the first build of a burst runs alone and
    -- warms the shared package store, the others follow.
    group_key       TEXT,
    status          TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running')),
    expected_mb     INTEGER NOT NULL CHECK (expected_mb > 0),
    cap_mb          INTEGER NOT NULL CHECK (cap_mb > 0),
    -- The transient unit's cgroup (relative to /sys/fs/cgroup) while it runs.
    cgroup          TEXT,
    owner           TEXT NOT NULL,
    heartbeat_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Why it waits: slots | subscription | group | memory | queue; position from 1.
    position        INTEGER,
    reason          TEXT,
    need_mb         INTEGER,
    free_mb         INTEGER,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at      TIMESTAMPTZ
);
CREATE UNIQUE INDEX build_jobs_deployment_idx ON build_jobs (deployment_id)
    WHERE deployment_id IS NOT NULL;

-- When a git source last finished a successful build (warm package store).
ALTER TABLE git_sources ADD COLUMN last_build_at TIMESTAMPTZ;

-- What a deployment's build used: peak and cap (MiB), and whether it ran out of memory.
ALTER TABLE deployments
    ADD COLUMN build_peak_mb INTEGER,
    ADD COLUMN build_memory_mb INTEGER,
    ADD COLUMN build_oom BOOLEAN NOT NULL DEFAULT false;

-- Monorepos (docs/git-deploy.md › Monorepos): the workspace packages the live release of a
-- site depends on and every package folder of its workspace (NULL: not resolved, the watch
-- paths decide), and why the last push deployed the site or not.
ALTER TABLE site_git
    ADD COLUMN workspace_deps     TEXT[],
    ADD COLUMN workspace_packages TEXT[],
    ADD COLUMN last_push_at       TIMESTAMPTZ,
    ADD COLUMN last_push_deployed BOOLEAN,
    ADD COLUMN last_push_reason   TEXT,
    -- A push arrived while a deployment was already running: deploy again once it ends.
    ADD COLUMN redeploy_pending   BOOLEAN NOT NULL DEFAULT false;

-- Why a webhook deployment was started (which changed path matched what).
ALTER TABLE deployments ADD COLUMN trigger_reason TEXT;
