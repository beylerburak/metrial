-- Extra processes of a node site (a worker, a second server): each one is
-- `metrial-app-<domain>-<name>.service`, run as the subscription user in its slice with the
-- site's environment plus its own variables.
CREATE TABLE site_processes (
    id         BIGSERIAL PRIMARY KEY,
    domain_id  BIGINT NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    name       TEXT NOT NULL CHECK (name ~ '^[a-z]([a-z0-9-]{0,30}[a-z0-9])?$' AND name NOT LIKE '%--%'),
    command    TEXT NOT NULL,
    -- Relative to the subscription home.
    workdir    TEXT NOT NULL,
    -- Added to (and overriding) the site's variables; same shape as site_runtimes.env.
    env        JSONB NOT NULL DEFAULT '[]',
    -- Own port from the app pool (unique with site_runtimes.port, serialized by the panel).
    port       INTEGER UNIQUE CHECK (port BETWEEN 1024 AND 65535),
    -- Desired state; it runs only while the site's app runs too.
    running    BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (domain_id, name)
);

-- Path prefixes of a node site proxied to one of its processes (`/api/` -> api).
CREATE TABLE site_routes (
    id           BIGSERIAL PRIMARY KEY,
    domain_id    BIGINT NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    process_id   BIGINT NOT NULL REFERENCES site_processes(id) ON DELETE CASCADE,
    path         TEXT NOT NULL CHECK (path ~ '^/.+/$' AND length(path) <= 100),
    strip_prefix BOOLEAN NOT NULL DEFAULT false,
    UNIQUE (domain_id, path)
);

CREATE INDEX site_routes_process_idx ON site_routes (process_id);
