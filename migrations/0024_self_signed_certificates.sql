-- Panel-generated temporary self-signed certificates: HTTPS for testing a site (an import
-- before the DNS moves) until Let's Encrypt can be issued; replaced automatically.
ALTER TABLE certificates DROP CONSTRAINT certificates_source_check;
ALTER TABLE certificates ADD CONSTRAINT certificates_source_check
    CHECK (source IN ('letsencrypt', 'custom', 'selfsigned'));
