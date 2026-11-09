-- Email hosting. The panel renders Postfix maps, the Dovecot passwd-file, OpenDKIM tables and
-- sieve scripts from these rows (see docs/mail.md); the rows are the source of truth.

-- Mail on a domain of a subscription. No row = no mail.
CREATE TABLE mail_domains (
    domain_id   BIGINT PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    -- Off = the server does not accept mail for the domain; mailboxes and data stay.
    enabled     BOOLEAN NOT NULL DEFAULT true,
    -- Addresses that get mail for unknown local parts; empty = reject unknown.
    catch_all   TEXT[] NOT NULL DEFAULT '{}',
    -- Current DKIM selector and the base64 public key (the private key stays on disk).
    dkim_selector TEXT,
    dkim_public   TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((dkim_selector IS NULL) = (dkim_public IS NULL))
);

CREATE TABLE mailboxes (
    id              BIGSERIAL PRIMARY KEY,
    domain_id       BIGINT NOT NULL REFERENCES mail_domains(domain_id) ON DELETE CASCADE,
    local_part      TEXT NOT NULL,
    -- Dovecot scheme prefix + PHC string, e.g. `{ARGON2ID}$argon2id$v=19$...`.
    password_hash   TEXT NOT NULL,
    -- 0 = unlimited (only on plans without a disk limit).
    quota_mb        INTEGER NOT NULL CHECK (quota_mb >= 0),
    autoreply_enabled BOOLEAN NOT NULL DEFAULT false,
    autoreply_subject TEXT NOT NULL DEFAULT '',
    autoreply_body    TEXT NOT NULL DEFAULT '',
    -- Last day the auto-reply is sent; NULL = no end.
    autoreply_until   DATE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (domain_id, local_part)
);

CREATE TABLE mail_aliases (
    id          BIGSERIAL PRIMARY KEY,
    domain_id   BIGINT NOT NULL REFERENCES mail_domains(domain_id) ON DELETE CASCADE,
    local_part  TEXT NOT NULL,
    targets     TEXT[] NOT NULL CHECK (cardinality(targets) > 0),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (domain_id, local_part)
);
