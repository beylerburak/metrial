CREATE TABLE security_settings (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    firewall jsonb NOT NULL DEFAULT '{}',
    brute_force jsonb NOT NULL DEFAULT '{"enabled":false,"threshold":5,"window_seconds":300,"ban_seconds":3600,"allowlist":[]}'
);
INSERT INTO security_settings DEFAULT VALUES;
CREATE TABLE security_bans (
    ip inet PRIMARY KEY,
    source text NOT NULL,
    expires_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE security_failures (
    id bigserial PRIMARY KEY,
    ip inet NOT NULL,
    source text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX security_failures_window ON security_failures (ip,created_at);
CREATE INDEX security_failures_cleanup ON security_failures (created_at);
CREATE TABLE domain_protection (
    domain_id bigint PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    settings jsonb NOT NULL
);
CREATE TABLE domain_basic_auth (
    domain_id bigint PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
    paths text[] NOT NULL,
    username text NOT NULL,
    password_hash text NOT NULL
);
CREATE TABLE security_rollbacks (
    generation text PRIMARY KEY,
    recorded_at timestamptz NOT NULL DEFAULT now()
);
