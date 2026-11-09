-- Every write done through the core, by any surface (UI, CLI, MCP, webhook, system).
-- No foreign keys on purpose: entries must outlive the records they describe.
CREATE TABLE action_log (
    id              BIGSERIAL PRIMARY KEY,
    at              TIMESTAMPTZ NOT NULL DEFAULT now(),
    actor_kind      TEXT NOT NULL CHECK (actor_kind IN ('user', 'cli', 'mcp', 'system', 'webhook')),
    -- Admin email, `cli`, `mcp:<token name>`, `system` or `webhook`.
    actor_label     TEXT NOT NULL,
    -- `<noun>.<verb>`, e.g. `subscription.suspend`.
    action          TEXT NOT NULL,
    target_type     TEXT,
    target_id       TEXT,
    target_label    TEXT,
    subscription_id BIGINT,
    result          TEXT NOT NULL CHECK (result IN ('ok', 'error')),
    error           TEXT,
    detail          JSONB NOT NULL DEFAULT '{}'
);

CREATE INDEX action_log_subscription_idx ON action_log (subscription_id, id DESC)
    WHERE subscription_id IS NOT NULL;
CREATE INDEX action_log_action_idx ON action_log (action, id DESC);
CREATE INDEX action_log_actor_idx ON action_log (actor_label, id DESC);

-- Bearer tokens for the HTTP MCP endpoint. Only the SHA-256 of the token is stored.
CREATE TABLE api_tokens (
    id           BIGSERIAL PRIMARY KEY,
    name         TEXT NOT NULL UNIQUE,
    token_hash   TEXT NOT NULL UNIQUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ
);
