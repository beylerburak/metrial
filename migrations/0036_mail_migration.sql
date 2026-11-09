-- Moving mail from another server domain by domain (docs/mail.md › Moving mail from another
-- server): extra mail host names with their certificates, the old servers, and the domains whose
-- mail is still there (proxied and relayed) until their cutover.

-- Extra names the mail server answers with a valid certificate (SNI), e.g. the old server's
-- `mail.example.net` that clients keep using. Key material stays in the TLS store.
CREATE TABLE mail_host_aliases (
    id               BIGSERIAL PRIMARY KEY,
    name             TEXT NOT NULL UNIQUE,
    -- How the current certificate came: DNS-01 through a provider, uploaded PEM, or copied from
    -- the old server (import source). NULL = no certificate yet.
    cert_source      TEXT CHECK (cert_source IN ('dns01', 'upload', 'import')),
    dns_provider_id  BIGINT REFERENCES dns_providers(id) ON DELETE RESTRICT,
    issuer           TEXT,
    expires_at       TIMESTAMPTZ,
    private_key_path TEXT,
    fullchain_path   TEXT,
    last_error       TEXT,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- An old mail server: where logins are proxied, mail is relayed and the final sync reads from.
CREATE TABLE mail_sources (
    id               BIGSERIAL PRIMARY KEY,
    name             TEXT NOT NULL UNIQUE,
    host             TEXT NOT NULL,
    imap_port        INTEGER NOT NULL DEFAULT 993 CHECK (imap_port BETWEEN 1 AND 65535),
    imap_tls         TEXT NOT NULL DEFAULT 'tls' CHECK (imap_tls IN ('tls', 'starttls', 'none')),
    pop3_port        INTEGER NOT NULL DEFAULT 995 CHECK (pop3_port BETWEEN 1 AND 65535),
    pop3_tls         TEXT NOT NULL DEFAULT 'tls' CHECK (pop3_tls IN ('tls', 'starttls', 'none')),
    smtp_port        INTEGER NOT NULL DEFAULT 25 CHECK (smtp_port BETWEEN 1 AND 65535),
    relay_port       INTEGER NOT NULL DEFAULT 25 CHECK (relay_port BETWEEN 1 AND 65535),
    relay_tls        TEXT NOT NULL DEFAULT 'may' CHECK (relay_tls IN ('encrypt', 'may', 'none')),
    relay_user       TEXT NOT NULL DEFAULT '',
    -- Encrypted (`enc:v1:...`), empty = none.
    relay_password   TEXT NOT NULL DEFAULT '',
    verify_cert      BOOLEAN NOT NULL DEFAULT false,
    -- Final sync: `imap` (doveadm over IMAP with a master user) or `import` (the Plesk importer's
    -- maildir copy over SSH from `import_source_id`).
    sync_method      TEXT NOT NULL DEFAULT 'imap' CHECK (sync_method IN ('imap', 'import')),
    master_user      TEXT NOT NULL DEFAULT '',
    master_password  TEXT NOT NULL DEFAULT '',
    import_source_id BIGINT REFERENCES import_sources(id) ON DELETE SET NULL,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A mail domain and where its mail is: `remote` (proxied to the source), `syncing` (cutover:
-- copying while still proxied), `final` (cutover: last copy, mail held here), `local`.
CREATE TABLE mail_remote_domains (
    id                BIGSERIAL PRIMARY KEY,
    name              TEXT NOT NULL UNIQUE,
    source_id         BIGINT NOT NULL REFERENCES mail_sources(id) ON DELETE RESTRICT,
    state             TEXT NOT NULL DEFAULT 'remote'
                      CHECK (state IN ('remote', 'syncing', 'final', 'local')),
    progress          TEXT,
    last_sync_at      TIMESTAMPTZ,
    last_sync_error   TEXT,
    -- Per mailbox: [{"address", "ok", "error"}] of the last sync.
    last_sync_report  JSONB NOT NULL DEFAULT '[]',
    cutover_at        TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX mail_remote_domains_source_idx ON mail_remote_domains (source_id);
