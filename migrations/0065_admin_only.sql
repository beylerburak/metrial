-- "Admin only" projects (docs/security.md): while set, the project does not exist for staff.
-- Only the platform owner's own projects can be.
ALTER TABLE subscriptions
    ADD COLUMN admin_only BOOLEAN NOT NULL DEFAULT false,
    ADD CONSTRAINT subscriptions_admin_only_platform CHECK (NOT admin_only OR customer_id IS NULL);

-- What stays hidden after such a project is deleted: the records that outlive it (action log,
-- backups) by its id, and the names free text knows it by.
CREATE TABLE admin_only_removed (
    subscription_id BIGINT PRIMARY KEY,
    names           TEXT[] NOT NULL,
    removed_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Every project that does not exist for staff, deleted ones included.
CREATE VIEW hidden_from_staff AS
SELECT id AS subscription_id FROM subscriptions WHERE admin_only
UNION
SELECT subscription_id FROM admin_only_removed;
