-- Git deployment: one repository per subscription, deployed into httpdocs.
CREATE TABLE git_repos (
    subscription_id BIGINT PRIMARY KEY REFERENCES subscriptions(id) ON DELETE CASCADE,
    url             TEXT NOT NULL,
    branch          TEXT NOT NULL,
    -- 32 random bytes, hex; the secret part of the public webhook URL.
    webhook_token   TEXT NOT NULL UNIQUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE deployments (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    trigger         TEXT NOT NULL CHECK (trigger IN ('manual', 'webhook')),
    status          TEXT NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    commit_sha      TEXT,
    commit_message  TEXT,
    log             TEXT NOT NULL DEFAULT '',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at      TIMESTAMPTZ,
    finished_at     TIMESTAMPTZ
);

CREATE INDEX deployments_subscription_idx ON deployments (subscription_id, id DESC);
-- At most one queued/running deployment per subscription.
CREATE UNIQUE INDEX deployments_one_active_idx ON deployments (subscription_id)
    WHERE status IN ('queued', 'running');
