-- Domains of a subscription: the main one plus additional domains, subdomains, aliases and
-- redirects. Names are unique across all subscriptions.
CREATE TABLE domains (
    id              BIGSERIAL PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    name            TEXT NOT NULL UNIQUE,
    kind            TEXT NOT NULL
                    CHECK (kind IN ('main', 'domain', 'subdomain', 'alias', 'redirect')),
    -- Relative to the subscription home (`httpdocs`, `shop.example.com`); NULL for redirects.
    docroot         TEXT,
    -- Also serve `www.<name>`.
    www             BOOLEAN NOT NULL DEFAULT false,
    redirect_url    TEXT,
    redirect_code   SMALLINT CHECK (redirect_code IN (301, 302)),
    force_https     BOOLEAN NOT NULL DEFAULT false,
    hsts            BOOLEAN NOT NULL DEFAULT false,
    http3           BOOLEAN NOT NULL DEFAULT false,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((kind = 'redirect') = (redirect_url IS NOT NULL AND redirect_code IS NOT NULL)),
    CHECK ((kind = 'redirect') = (docroot IS NULL))
);

CREATE UNIQUE INDEX domains_one_main_idx ON domains (subscription_id) WHERE kind = 'main';
CREATE INDEX domains_subscription_idx ON domains (subscription_id, id);

INSERT INTO domains (subscription_id, name, kind, docroot, www)
SELECT id, domain, 'main', 'httpdocs', true FROM subscriptions;

-- The certificate a domain serves (at most one). Key material stays on disk (panel-owned
-- TLS directory); only paths and metadata are stored.
CREATE TABLE certificates (
    domain_id          BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    source             TEXT NOT NULL CHECK (source IN ('letsencrypt', 'custom')),
    issuer             TEXT NOT NULL,
    names              TEXT[] NOT NULL,
    expires_at         TIMESTAMPTZ NOT NULL,
    auto_renew         BOOLEAN NOT NULL,
    private_key_path   TEXT NOT NULL,
    fullchain_path     TEXT NOT NULL,
    issued_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_renewal_at    TIMESTAMPTZ,
    last_renewal_error TEXT
);

CREATE INDEX certificates_expires_idx ON certificates (expires_at);
