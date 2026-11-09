ALTER TABLE plans ADD COLUMN shell_access text NOT NULL DEFAULT 'sftp' CHECK (shell_access IN ('none','sftp','ssh'));
CREATE TABLE subscription_ssh_keys (id bigserial PRIMARY KEY, subscription_id bigint NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE, public_key text NOT NULL, UNIQUE(subscription_id, public_key));
