-- Cached facts the "is it OK?" views read without doing any lookup or walk of their own
-- (docs/features.md, "Health and attention").
--
-- domains.dns_state: the status of the last DNS check (`ok`, `partial`, `mismatch`, `missing`,
-- `cloudflare`, `unconfigured`), written by the DNS check and the hourly background pass.
ALTER TABLE domains
    ADD COLUMN dns_state      TEXT,
    ADD COLUMN dns_checked_at TIMESTAMPTZ;

-- subscriptions.disk_used_bytes: the size of the home at the last measurement (the file
-- manager's disk usage call and the background pass); NULL = not measured yet.
ALTER TABLE subscriptions
    ADD COLUMN disk_used_bytes BIGINT,
    ADD COLUMN disk_checked_at TIMESTAMPTZ;
