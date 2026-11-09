-- Taking mail over from Plesk without clients noticing (docs/mail.md › Outbound relays, Client
-- compatibility): outbound relays (smarthosts) with their rules, the client layout of a mailbox and
-- the hashes for the challenge-response logins (CRAM-MD5, DIGEST-MD5) old clients use.

-- A smarthost: mail matching one of its rules leaves through it (SASL login over TLS).
CREATE TABLE mail_relays (
    id         BIGSERIAL PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    host       TEXT NOT NULL,
    port       INTEGER NOT NULL DEFAULT 587 CHECK (port BETWEEN 1 AND 65535),
    -- `encrypt` (STARTTLS required), `tls` (TLS from the first byte, 465), `may`, `none`.
    tls        TEXT NOT NULL DEFAULT 'encrypt' CHECK (tls IN ('encrypt', 'tls', 'may', 'none')),
    username   TEXT NOT NULL DEFAULT '',
    -- Encrypted (`enc:v1:...`), empty = no login.
    password   TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- What leaves through a relay: mail TO a recipient domain (`recipient`), mail FROM a sending domain
-- (`sender`), or everything else (`default`, no domain). A domain has at most one rule per kind.
CREATE TABLE mail_relay_rules (
    id         BIGSERIAL PRIMARY KEY,
    relay_id   BIGINT NOT NULL REFERENCES mail_relays(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('recipient', 'sender', 'default')),
    domain     TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((kind = 'default') = (domain = '')),
    UNIQUE (kind, domain)
);
CREATE INDEX mail_relay_rules_relay ON mail_relay_rules (relay_id);

-- `metrial` (folders at the top, `Junk`) or `plesk` (folders under `INBOX.`, `Spam`, POP3 UIDs as
-- Plesk numbers them): what the mailbox's mail clients already know.
ALTER TABLE mailboxes
    ADD COLUMN client_layout TEXT NOT NULL DEFAULT 'metrial'
        CHECK (client_layout IN ('metrial', 'plesk')),
    -- Encrypted `{CRAM-MD5}… {DIGEST-MD5}…` (empty: password set before 0042).
    ADD COLUMN legacy_hashes TEXT NOT NULL DEFAULT '';

-- Cutover from a pre-staged copy of the old server's maildirs (docs/mail.md › Cutover): the folder
-- below /var/lib/metrial/mail-staging that holds `<domain>/<user>/Maildir` (rsynced beforehand; the
-- cutover brings the domain up to date over the import source's SSH login while its mail is held).
ALTER TABLE mail_sources
    ADD COLUMN staging_dir TEXT NOT NULL DEFAULT '',
    DROP CONSTRAINT mail_sources_sync_method_check,
    ADD CONSTRAINT mail_sources_sync_method_check
        CHECK (sync_method IN ('imap', 'import', 'staged'));
