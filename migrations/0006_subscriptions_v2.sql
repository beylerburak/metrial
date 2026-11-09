-- Subscription term: runs from starts_at through ends_at (inclusive); no ends_at = no end.
ALTER TABLE subscriptions ADD COLUMN starts_at DATE NOT NULL DEFAULT CURRENT_DATE;
ALTER TABLE subscriptions ADD COLUMN ends_at DATE;
ALTER TABLE subscriptions ADD CONSTRAINT subscriptions_term_check
    CHECK (ends_at IS NULL OR ends_at >= starts_at);
-- Why a suspended subscription is suspended: by hand, or because its term ended.
ALTER TABLE subscriptions ADD COLUMN suspend_reason TEXT
    CHECK (suspend_reason IN ('manual', 'expired'));
UPDATE subscriptions SET suspend_reason = 'manual' WHERE status = 'suspended';
CREATE INDEX subscriptions_ends_at_idx ON subscriptions (ends_at)
    WHERE ends_at IS NOT NULL AND status = 'active';

ALTER TABLE customers ADD COLUMN phone TEXT;
ALTER TABLE customers ADD COLUMN company TEXT;
ALTER TABLE customers ADD COLUMN notes TEXT;

-- Admin notifications (header bell). No foreign keys: a notification outlives its subject,
-- e.g. a failed provisioning never got a subscription row.
CREATE TABLE notifications (
    id              BIGSERIAL PRIMARY KEY,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- subscription.expiring, subscription.expired, deployment.failed, subscription.provision_failed
    kind            TEXT NOT NULL,
    subscription_id BIGINT,
    -- Usually the domain.
    label           TEXT NOT NULL,
    detail          JSONB NOT NULL DEFAULT '{}',
    -- Notifications that must be sent once carry a key; a second insert is ignored.
    dedupe_key      TEXT UNIQUE,
    read_at         TIMESTAMPTZ
);

CREATE INDEX notifications_unread_idx ON notifications (id DESC) WHERE read_at IS NULL;
