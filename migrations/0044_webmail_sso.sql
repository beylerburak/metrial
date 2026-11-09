-- One-click webmail (docs/mail.md › Webmail › Single sign-on): a single-use login link into
-- Roundcube for one mailbox. Only the SHA-256 of the token is stored; the token itself is only in
-- the link. Redeeming deletes the row (single use); rows older than a minute are swept.
CREATE TABLE webmail_sso_tokens (
    token_hash  TEXT PRIMARY KEY,
    mailbox_id  BIGINT NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
    -- The webmail host the link was made for (`webmail.<domain>`); another host does not redeem it.
    host        TEXT NOT NULL,
    -- The panel client's address when the link was made in the web UI; Roundcube's visitor must
    -- match it (IPv6: same /64). NULL for CLI/MCP links.
    client_ip   TEXT,
    expires_at  TIMESTAMPTZ NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX webmail_sso_tokens_expires ON webmail_sso_tokens (expires_at);
