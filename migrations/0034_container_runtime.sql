-- The `container` runtime: rootless Podman as the subscription user (docs/dokploy-parity.md, item 4).
ALTER TABLE site_runtimes DROP CONSTRAINT site_runtimes_runtime_check;
ALTER TABLE site_runtimes ADD CONSTRAINT site_runtimes_runtime_check
    CHECK (runtime IN ('static', 'php', 'node', 'container'));
ALTER TABLE site_runtimes ADD CONSTRAINT site_runtimes_container_port_check
    CHECK (runtime <> 'container' OR port IS NOT NULL);

-- Container settings of a domain (kept when the domain switches to another runtime). The
-- environment, host port, restart_on_deploy and running live in site_runtimes as for node.
CREATE TABLE site_containers (
    domain_id      BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    -- build: Dockerfile from the site's files; image: registry reference.
    source         TEXT NOT NULL DEFAULT 'build' CHECK (source IN ('build', 'image')),
    -- Normalized reference (docker.io/library/nginx:alpine) for source image.
    image          TEXT NOT NULL DEFAULT '' CHECK (length(image) <= 255),
    -- Build context relative to the subscription home ('' = the site's document root, where
    -- per-site git deploy puts the live release) and the Dockerfile relative to the context.
    context        TEXT NOT NULL DEFAULT '',
    dockerfile     TEXT NOT NULL DEFAULT 'Dockerfile',
    -- Port the container listens on ($PORT inside); the host side is site_runtimes.port.
    container_port INTEGER NOT NULL DEFAULT 3000 CHECK (container_port BETWEEN 1 AND 65535),
    -- [{"name": "data", "path": "volumes/data", "target": "/data"}]: folders under the home.
    volumes        JSONB NOT NULL DEFAULT '[]',
    -- Optional MemoryMax of the site on top of the subscription slice.
    memory_mb      INTEGER CHECK (memory_mb IS NULL OR memory_mb BETWEEN 16 AND 1048576),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (source <> 'image' OR image <> '')
);
