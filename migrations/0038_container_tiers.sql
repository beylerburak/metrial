-- Container capability tiers (docs/container-tiers.md). A plan allows `standard` or `extended`
-- containers; a subscription may override it (admins only). `trusted` exists only on
-- subscriptions without a customer (platform-owned): the database refuses it for a customer's
-- subscription, and refuses giving a trusted subscription to a customer.
ALTER TABLE plans ADD COLUMN container_tier TEXT NOT NULL DEFAULT 'standard'
    CHECK (container_tier IN ('standard', 'extended'));

ALTER TABLE subscriptions ADD COLUMN container_tier TEXT
    CHECK (container_tier IN ('standard', 'extended', 'trusted'));
ALTER TABLE subscriptions ADD CONSTRAINT subscriptions_trusted_platform_only
    CHECK (container_tier IS DISTINCT FROM 'trusted' OR customer_id IS NULL);

-- Site containers: capabilities, devices and security options beyond Podman's defaults,
-- checked against the subscription's tier.
ALTER TABLE site_containers ADD COLUMN cap_add JSONB NOT NULL DEFAULT '[]';
ALTER TABLE site_containers ADD COLUMN devices JSONB NOT NULL DEFAULT '[]';
-- systempaths=unconfined: /proc and /sys unmasked (nested Podman, bubblewrap with a fresh /proc).
ALTER TABLE site_containers ADD COLUMN unmask BOOLEAN NOT NULL DEFAULT false;
