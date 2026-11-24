-- Staff logins (employees who work on every customer's subscriptions without full admin power)
-- and API tokens owned by a login.

-- `admin`: full power; `staff`: every subscription, only the allowed admin operations;
-- `customer`: one customer's subscriptions. (0014 made the unnamed column check.)
ALTER TABLE users DROP CONSTRAINT users_role_check;
ALTER TABLE users ADD CONSTRAINT users_role_check
    CHECK (role IN ('admin', 'staff', 'customer'));

-- A token with a `user_id` acts as that login's role at every use (a disabled or deleted login
-- ends it). Without one it is an admin token, or scoped to `customer_id`, as before.
ALTER TABLE api_tokens ADD COLUMN user_id BIGINT REFERENCES users(id) ON DELETE CASCADE;
ALTER TABLE api_tokens ADD CONSTRAINT api_tokens_owner_check
    CHECK (user_id IS NULL OR customer_id IS NULL);
CREATE INDEX api_tokens_user_idx ON api_tokens (user_id) WHERE user_id IS NOT NULL;
