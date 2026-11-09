-- Each subscription owns one Linux user; PHP is an optional per-subscription handler.
ALTER TABLE subscriptions ADD COLUMN sys_user TEXT;
UPDATE subscriptions SET sys_user = 'm' || id;
ALTER TABLE subscriptions ALTER COLUMN sys_user SET NOT NULL;
ALTER TABLE subscriptions ADD CONSTRAINT subscriptions_sys_user_key UNIQUE (sys_user);
ALTER TABLE subscriptions ADD COLUMN php_enabled BOOLEAN NOT NULL DEFAULT true;
