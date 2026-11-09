-- Per-site git deploy (docs/dokploy-parity.md, work item 3).
--
-- A git source is one repository URL used by a subscription: it owns the deploy key (one per
-- subscription + repository, since git hosts accept a key on one repository only) and the
-- webhook token. Sites (domains) deploy from a source with their own branch, subdirectory
-- (monorepos), build settings and releases.
CREATE TABLE git_sources (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    url             TEXT NOT NULL,
    -- 32 random bytes, hex; the secret part of the public webhook URL.
    webhook_token   TEXT NOT NULL UNIQUE,
    -- File name of the deploy key in `<home>/.ssh/` (`id_ed25519` for keys made before 0033).
    key_name        TEXT NOT NULL CHECK (key_name ~ '^[a-z0-9_-]{1,40}$'),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (subscription_id, url)
);

CREATE TABLE site_git (
    domain_id          BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    source_id          BIGINT NOT NULL REFERENCES git_sources(id),
    branch             TEXT NOT NULL,
    -- Folder of the repository the site is built from; '' = the repository root.
    subdir             TEXT NOT NULL DEFAULT '' CHECK (length(subdir) <= 200),
    -- More repository paths whose changes redeploy the site (shared packages of a monorepo).
    watch_paths        TEXT[] NOT NULL DEFAULT '{}',
    build_command      TEXT
                       CHECK (build_command IS NULL OR length(build_command) BETWEEN 1 AND 2000),
    publish_dir        TEXT NOT NULL DEFAULT '.' CHECK (length(publish_dir) BETWEEN 1 AND 200),
    -- [{"key", "value", "secret"}]; secret values encrypted (core::crypto).
    build_env          JSONB NOT NULL DEFAULT '[]'::jsonb,
    keep_releases      INTEGER NOT NULL DEFAULT 5 CHECK (keep_releases BETWEEN 1 AND 50),
    -- Deploy on webhook pushes.
    auto_deploy        BOOLEAN NOT NULL DEFAULT true,
    -- The deployment whose release folder is live.
    live_deployment_id BIGINT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX site_git_source_idx ON site_git (source_id);

-- Existing repositories move to the subscription's main domain; the deploy key and the webhook
-- URL stay the same.
INSERT INTO git_sources (subscription_id, url, webhook_token, key_name, created_at)
SELECT subscription_id, url, webhook_token, 'id_ed25519', created_at FROM git_repos;

INSERT INTO site_git (domain_id, source_id, branch, build_command, publish_dir, build_env,
                      created_at)
SELECT d.id, s.id, r.branch, r.build_command, r.publish_dir, r.build_env, r.created_at
FROM git_repos r
JOIN git_sources s ON s.subscription_id = r.subscription_id
JOIN domains d ON d.subscription_id = r.subscription_id AND d.kind = 'main';

DROP TABLE git_repos;

-- Deployments belong to a site. `release_kept`: the release folder of this deployment exists
-- (it can be made live again). Rollbacks are deployments of kind `rollback` that point at the
-- deployment whose release they made live.
ALTER TABLE deployments
    ADD COLUMN domain_id BIGINT REFERENCES domains(id) ON DELETE CASCADE,
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'deploy' CHECK (kind IN ('deploy', 'rollback')),
    ADD COLUMN release_of BIGINT REFERENCES deployments(id) ON DELETE SET NULL,
    ADD COLUMN release_kept BOOLEAN NOT NULL DEFAULT false;

UPDATE deployments x SET domain_id = d.id
FROM domains d WHERE d.subscription_id = x.subscription_id AND d.kind = 'main';
DELETE FROM deployments WHERE domain_id IS NULL;
ALTER TABLE deployments ALTER COLUMN domain_id SET NOT NULL;

-- At most one queued/running deployment per site (was: per subscription).
DROP INDEX deployments_one_active_idx;
CREATE UNIQUE INDEX deployments_one_active_idx ON deployments (domain_id)
    WHERE status IN ('queued', 'running');
CREATE INDEX deployments_domain_idx ON deployments (domain_id, id DESC);

-- Subscription groups (free-form tags) and environment variables shared by all sites of a
-- subscription (builds and node apps; a site's own variable with the same name wins).
ALTER TABLE subscriptions
    ADD COLUMN tags TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN shared_env JSONB NOT NULL DEFAULT '[]'::jsonb;
