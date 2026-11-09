-- Block-path rules of a domain: requests to the path answer 403 or 404 before nginx picks a
-- location (see src/hosting/security/block.rs). `extension` is '' or a lower-case file
-- extension that narrows a prefix rule (PHP files under /wp-content/uploads/).
CREATE TABLE domain_block_rules (
    id bigserial PRIMARY KEY,
    domain_id bigint NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    path text NOT NULL CHECK (path LIKE '/%' AND length(path) <= 256),
    match_kind text NOT NULL CHECK (match_kind IN ('exact', 'prefix')),
    extension text NOT NULL DEFAULT '' CHECK (extension = '' OR match_kind = 'prefix'),
    status smallint NOT NULL CHECK (status IN (403, 404)),
    -- Where the rule came from: '' (made here) or the imported file and line.
    note text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (domain_id, path, match_kind, extension)
);

-- The certificate of webmail.<domain> when the domain's own certificate does not cover it (a
-- custom certificate for the domain and www only, or no certificate because the apex points
-- elsewhere). Issued for that name alone (Let's Encrypt, HTTP-01 or DNS-01), stored in the TLS
-- store under webmail.<domain>, renewed by the renewal job. A row without paths records the
-- last failed attempt.
CREATE TABLE webmail_certificates (
    domain_id        BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    issuer           TEXT,
    names            TEXT[] NOT NULL DEFAULT '{}',
    expires_at       TIMESTAMPTZ,
    private_key_path TEXT,
    fullchain_path   TEXT,
    issued_at        TIMESTAMPTZ,
    last_attempt_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_error       TEXT,
    CHECK ((private_key_path IS NULL) = (fullchain_path IS NULL))
);
