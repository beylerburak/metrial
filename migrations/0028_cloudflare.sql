-- Sites proxied by Cloudflare (docs/cloudflare.md).

-- One row: the server-wide visitor-IP restore (nginx `conf.d/metrial-realip.conf`) and the
-- Cloudflare address list it trusts. `ranges` is NULL while the list shipped with the binary is
-- used; a fetched list replaces it only after validation (public, canonical, not too broad).
CREATE TABLE cloudflare_settings (
    id                   boolean PRIMARY KEY DEFAULT true CHECK (id),
    enabled              boolean NOT NULL DEFAULT true,
    auto_refresh         boolean NOT NULL DEFAULT true,
    ranges               jsonb,
    refreshed_at         timestamptz,
    refresh_attempted_at timestamptz,
    refresh_error        text,
    applied_at           timestamptz,
    apply_error          text
);
INSERT INTO cloudflare_settings DEFAULT VALUES;

-- The domain's public names resolved only to Cloudflare addresses at the last DNS check.
ALTER TABLE domains ADD COLUMN behind_cloudflare boolean NOT NULL DEFAULT false;
