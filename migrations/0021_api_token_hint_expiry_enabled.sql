-- API token display hint (last 4 characters of the token, never the token), optional expiry and an
-- enabled switch. Existing tokens have no hint, never expire and stay enabled.
ALTER TABLE api_tokens
    ADD COLUMN hint       TEXT CHECK (hint IS NULL OR char_length(hint) = 4),
    ADD COLUMN expires_at TIMESTAMPTZ,
    ADD COLUMN enabled    BOOLEAN NOT NULL DEFAULT true;
