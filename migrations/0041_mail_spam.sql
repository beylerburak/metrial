-- Spam filtering (rspamd, docs/mail.md#spam-filtering): the server's settings, and per domain and
-- per mailbox overrides. A NULL override inherits (mailbox from domain from server); the allow and
-- deny lists of a domain and its mailbox add up. The panel renders rspamd's policy and the Sieve
-- rules from these rows.

CREATE TABLE mail_spam_settings (
    -- One row.
    id            BOOLEAN PRIMARY KEY DEFAULT true CHECK (id),
    -- Off: nothing is rejected or filed (scores are still added).
    enabled       BOOLEAN NOT NULL DEFAULT true,
    -- Below the reject score: `junk` = mark and file into Junk, `header` = mark only.
    action        TEXT NOT NULL DEFAULT 'junk' CHECK (action IN ('header', 'junk')),
    junk_score    DOUBLE PRECISION NOT NULL DEFAULT 6 CHECK (junk_score BETWEEN 0.5 AND 999),
    reject        BOOLEAN NOT NULL DEFAULT true,
    reject_score  DOUBLE PRECISION NOT NULL DEFAULT 15 CHECK (reject_score BETWEEN 0.5 AND 999),
    -- Greylisting of suspicious mail from unknown senders (rspamd's Redis, from mail-setup.sh).
    greylist      BOOLEAN NOT NULL DEFAULT true,
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO mail_spam_settings DEFAULT VALUES;

CREATE TABLE mail_spam_policies (
    id            BIGSERIAL PRIMARY KEY,
    -- Exactly one of them.
    domain_id     BIGINT REFERENCES mail_domains(domain_id) ON DELETE CASCADE,
    mailbox_id    BIGINT REFERENCES mailboxes(id) ON DELETE CASCADE,
    enabled       BOOLEAN,
    action        TEXT CHECK (action IN ('header', 'junk')),
    junk_score    DOUBLE PRECISION CHECK (junk_score BETWEEN 0.5 AND 999),
    reject        BOOLEAN,
    reject_score  DOUBLE PRECISION CHECK (reject_score BETWEEN 0.5 AND 999),
    -- Sender addresses (`user@domain`) or domains (covering their subdomains).
    allow         TEXT[] NOT NULL DEFAULT '{}' CHECK (cardinality(allow) <= 200),
    deny          TEXT[] NOT NULL DEFAULT '{}' CHECK (cardinality(deny) <= 200),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((domain_id IS NULL) <> (mailbox_id IS NULL))
);
CREATE UNIQUE INDEX mail_spam_policies_domain ON mail_spam_policies (domain_id) WHERE domain_id IS NOT NULL;
CREATE UNIQUE INDEX mail_spam_policies_mailbox ON mail_spam_policies (mailbox_id) WHERE mailbox_id IS NOT NULL;
