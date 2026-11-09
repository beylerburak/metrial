-- Secrets at rest: one encrypted marker proves that the master key (METRIAL_SECRET_KEY or the
-- key file) is the one the stored secrets were encrypted with. Secret values themselves stay
-- in their existing JSON columns, as `enc:v1:...` strings.
CREATE TABLE secret_check (
    id    SMALLINT PRIMARY KEY CHECK (id = 1),
    token TEXT NOT NULL
);

-- Redirect domains: 307/308 and an option to keep the request path and query.
ALTER TABLE domains DROP CONSTRAINT domains_redirect_code_check;
ALTER TABLE domains ADD CONSTRAINT domains_redirect_code_check
    CHECK (redirect_code IN (301, 302, 307, 308));
ALTER TABLE domains ADD COLUMN redirect_keep_path BOOLEAN NOT NULL DEFAULT false;
