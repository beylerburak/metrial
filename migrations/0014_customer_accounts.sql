-- Customer logins and scoped access: roles, invites, TOTP, session details, scoped tokens.

-- `admin` sees everything; a `customer` login belongs to exactly one customer.
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'admin'
    CHECK (role IN ('admin', 'customer'));
ALTER TABLE users ADD COLUMN customer_id BIGINT REFERENCES customers(id) ON DELETE CASCADE;
ALTER TABLE users ADD CONSTRAINT users_role_customer_check
    CHECK ((role = 'customer') = (customer_id IS NOT NULL));
ALTER TABLE users ADD COLUMN disabled_at TIMESTAMPTZ;
ALTER TABLE users ADD COLUMN last_login_at TIMESTAMPTZ;
-- RFC 6238 secret (base32). Pending until `totp_enabled_at` is set by a confirmed code.
ALTER TABLE users ADD COLUMN totp_secret TEXT;
ALTER TABLE users ADD COLUMN totp_enabled_at TIMESTAMPTZ;
-- Last accepted time step, so a code cannot be used twice.
ALTER TABLE users ADD COLUMN totp_last_step BIGINT;
CREATE INDEX users_customer_id_idx ON users (customer_id) WHERE customer_id IS NOT NULL;

-- Single-use recovery codes for TOTP (SHA-256 only).
CREATE TABLE user_recovery_codes (
    id        BIGSERIAL PRIMARY KEY,
    user_id   BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL,
    used_at   TIMESTAMPTZ
);
CREATE INDEX user_recovery_codes_user_idx ON user_recovery_codes (user_id);

-- Set-password links (invite or admin reset). Only the SHA-256 of the token is stored.
CREATE TABLE user_invites (
    token_hash TEXT PRIMARY KEY,
    user_id    BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose    TEXT NOT NULL CHECK (purpose IN ('invite', 'reset')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX user_invites_user_idx ON user_invites (user_id);

-- Session list in the user menu, and "log in as customer" on the admin's own session.
ALTER TABLE sessions ADD COLUMN last_seen_at TIMESTAMPTZ;
ALTER TABLE sessions ADD COLUMN ip TEXT;
ALTER TABLE sessions ADD COLUMN user_agent TEXT;
ALTER TABLE sessions ADD COLUMN as_customer_id BIGINT REFERENCES customers(id) ON DELETE SET NULL;

-- A token is either an admin token (NULL) or scoped to one customer.
ALTER TABLE api_tokens ADD COLUMN customer_id BIGINT REFERENCES customers(id) ON DELETE CASCADE;

-- Customer logins (and admins impersonating a customer) act as `customer`.
ALTER TABLE action_log DROP CONSTRAINT action_log_actor_kind_check;
ALTER TABLE action_log ADD CONSTRAINT action_log_actor_kind_check
    CHECK (actor_kind IN ('user', 'customer', 'cli', 'mcp', 'system', 'webhook'));
