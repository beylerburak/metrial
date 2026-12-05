-- What the site's nginx access log keeps of the request URI.
--   full:  nginx's combined format (query strings included, today's behaviour)
--   strip: the same with $uri instead of the request URI (no query strings on disk)
--   off:   no access log (traffic statistics of the site stay empty)
ALTER TABLE domains
    ADD COLUMN access_log_query TEXT NOT NULL DEFAULT 'full'
        CHECK (access_log_query IN ('full', 'strip', 'off'));
