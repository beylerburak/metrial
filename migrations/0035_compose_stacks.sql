-- Compose stacks: a compose file run as one Podman pod of the subscription user, one unit per
-- service (docs/dokploy-parity.md, item 5).
CREATE TABLE compose_stacks (
    id                 BIGSERIAL PRIMARY KEY,
    subscription_id    BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    name               TEXT NOT NULL CHECK (name ~ '^[a-z0-9][a-z0-9-]{0,31}$'),
    -- raw: the pasted YAML below; git: the file `file` in the live release of the site
    -- `domain_id` (its document root, where per-site git deploy publishes).
    source             TEXT NOT NULL CHECK (source IN ('raw', 'git')),
    yaml               TEXT NOT NULL DEFAULT '' CHECK (length(yaml) <= 262144),
    domain_id          BIGINT REFERENCES domains(id) ON DELETE SET NULL,
    file               TEXT NOT NULL DEFAULT 'compose.yaml' CHECK (length(file) <= 255),
    -- Interpolation variables [{"key","value","secret"}] (secret values sealed, core::crypto).
    env                JSONB NOT NULL DEFAULT '[]',
    running            BOOLEAN NOT NULL DEFAULT true,
    -- Rebuild and restart after a deployment or rollback of the source site.
    redeploy_on_deploy BOOLEAN NOT NULL DEFAULT true,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (subscription_id, name),
    CHECK (source <> 'raw' OR yaml <> '')
);
CREATE INDEX compose_stacks_domain_idx ON compose_stacks (domain_id);

-- A domain (or a path prefix of it) served by a stack: nginx proxies to 127.0.0.1:port, published
-- by the stack's pod to container_port (the services share one network namespace, `service` names
-- who listens). Routes of one stack to the same container port share the host port. Every routed
-- domain has a `/` route; path prefixes (`/api/`) go to other service ports (node site model).
CREATE TABLE compose_routes (
    id             BIGSERIAL PRIMARY KEY,
    domain_id      BIGINT NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    stack_id       BIGINT NOT NULL REFERENCES compose_stacks(id) ON DELETE CASCADE,
    path           TEXT NOT NULL DEFAULT '/'
                   CHECK (path = '/' OR (path ~ '^/.+/$' AND length(path) <= 100)),
    strip_prefix   BOOLEAN NOT NULL DEFAULT false,
    service        TEXT NOT NULL,
    container_port INTEGER NOT NULL CHECK (container_port BETWEEN 1 AND 65535),
    port           INTEGER NOT NULL CHECK (port BETWEEN 1024 AND 65535),
    UNIQUE (domain_id, path)
);
CREATE INDEX compose_routes_stack_idx ON compose_routes (stack_id);
