-- Customer databases (MariaDB/MySQL or PostgreSQL), tracked so plan limits and cleanup work.
-- The database server is the source of truth for sizes; passwords are never stored.
CREATE TABLE databases (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE RESTRICT,
    engine          TEXT NOT NULL CHECK (engine IN ('mysql', 'postgres')),
    name            TEXT NOT NULL,
    db_user         TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (engine, name)
);

CREATE INDEX databases_subscription_id_idx ON databases(subscription_id);

-- Per-subscription PHP: chosen version (NULL = the plan's version) and pool settings
-- (`PhpSettings` as JSON). On/off stays `subscriptions.php_enabled`.
CREATE TABLE subscription_php (
    subscription_id BIGINT PRIMARY KEY REFERENCES subscriptions(id) ON DELETE CASCADE,
    version         TEXT,
    settings        JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
