-- DNS providers (admin-managed credentials for ACME DNS-01), a provider per domain, wildcard
-- certificates and pending manual DNS challenges; backup quota per plan.
CREATE TABLE dns_providers (
    id         BIGSERIAL PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    kind       TEXT NOT NULL CHECK (kind IN ('cloudflare', 'manual', 'challtestsrv')),
    -- Encrypted JSON (`enc:v1:...`) with the credentials; empty for `manual`.
    config     TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- NULL = manual (the TXT record is shown and the user verifies).
ALTER TABLE domains ADD COLUMN dns_provider_id BIGINT REFERENCES dns_providers(id) ON DELETE RESTRICT;
ALTER TABLE certificates ADD COLUMN wildcard BOOLEAN NOT NULL DEFAULT false;

-- A started, not yet verified manual wildcard order.
CREATE TABLE dns_challenges (
    domain_id  BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    order_url  TEXT NOT NULL,
    records    JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 0 = unlimited.
ALTER TABLE plans
    ADD COLUMN backup_max_count INTEGER NOT NULL DEFAULT 0 CHECK (backup_max_count >= 0),
    ADD COLUMN backup_max_mb    INTEGER NOT NULL DEFAULT 0 CHECK (backup_max_mb >= 0);
