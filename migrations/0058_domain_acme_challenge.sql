-- How a domain's Let's Encrypt certificate proves control: `http-01` (default) or `dns-01`
-- through the DNS provider in `dns_provider_id`. Issuance and automatic renewal both follow it.
ALTER TABLE domains
    ADD COLUMN acme_challenge TEXT NOT NULL DEFAULT 'http-01'
    CHECK (acme_challenge IN ('http-01', 'dns-01'));
