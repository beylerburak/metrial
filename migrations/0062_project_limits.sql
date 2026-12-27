-- A subscription without a plan is the platform owner's own project. Its limits are its own
-- (docs/hosting-model.md, "Projects and limits"); any subscription may override single limits of
-- its plan. Additive: rows with a plan read and write exactly as before.

-- A customer's subscription always has a plan (the check below); existing rows all have one.
ALTER TABLE subscriptions ALTER COLUMN plan_id DROP NOT NULL;
ALTER TABLE subscriptions ADD CONSTRAINT subscriptions_customer_has_plan
    CHECK (plan_id IS NOT NULL OR customer_id IS NULL);

-- Own limits: NULL = the plan's value, else unlimited; 0 = unlimited.
CREATE TABLE subscription_limits (
    subscription_id BIGINT PRIMARY KEY REFERENCES subscriptions(id) ON DELETE CASCADE,
    disk_mb         INTEGER CHECK (disk_mb >= 0),
    cpu_percent     INTEGER CHECK (cpu_percent >= 0),
    memory_mb       INTEGER CHECK (memory_mb >= 0),
    tasks_max       INTEGER CHECK (tasks_max >= 0),
    -- PHP version of a project without a plan, unless `subscription_php` chooses one.
    php_version     TEXT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- The limits that apply. Everything that enforces or shows a limit reads this view, never
-- `plans`: own value, else the plan's, else unlimited (0).
CREATE VIEW effective_limits AS
SELECT s.id AS subscription_id,
       p.id AS plan_id,
       p.name AS plan_name,
       COALESCE(l.disk_mb, p.disk_mb, 0) AS disk_mb,
       COALESCE(p.traffic_mb, 0) AS traffic_mb,
       COALESCE(p.max_domains, 0) AS max_domains,
       COALESCE(p.max_databases, 0) AS max_databases,
       COALESCE(p.max_mailboxes, 0) AS max_mailboxes,
       COALESCE(l.cpu_percent, p.cpu_percent, 0) AS cpu_percent,
       COALESCE(l.memory_mb, p.memory_mb, 0) AS memory_mb,
       COALESCE(l.tasks_max, p.tasks_max, 0) AS tasks_max,
       COALESCE(p.backup_max_count, 0) AS backup_max_count,
       COALESCE(p.backup_max_mb, 0) AS backup_max_mb,
       COALESCE(p.php_version, l.php_version, '8.3') AS php_version,
       -- Without a plan the project is the server owner's own: SSH is on.
       COALESCE(p.shell_access, 'ssh') AS shell_access,
       COALESCE(p.container_tier, 'standard') AS container_tier
FROM subscriptions s
LEFT JOIN plans p ON p.id = s.plan_id
LEFT JOIN subscription_limits l ON l.subscription_id = s.id;
