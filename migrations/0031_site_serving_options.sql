-- Serving options of a domain that serves files (static, PHP, node with static fallback).
ALTER TABLE site_runtimes
    -- files: $uri $uri/; clean_urls: also $uri.html; spa: unknown paths serve /index.html.
    ADD COLUMN url_mode    TEXT  NOT NULL DEFAULT 'files'
        CHECK (url_mode IN ('files', 'clean_urls', 'spa')),
    -- [{"name": "X-Robots-Tag", "value": "noindex, nofollow"}, ...] (allowlisted names).
    ADD COLUMN headers     JSONB NOT NULL DEFAULT '[]',
    -- off | sensible (images and fonts 1 year, CSS and JavaScript 7 days).
    ADD COLUMN asset_cache TEXT  NOT NULL DEFAULT 'off'
        CHECK (asset_cache IN ('off', 'sensible')),
    ADD CHECK (url_mode <> 'spa' OR runtime = 'static');
