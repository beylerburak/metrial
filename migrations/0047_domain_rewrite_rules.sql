-- Rewrite rules of a domain (what Apache's RewriteRule did for sites moved from Plesk): a request
-- path (exact, prefix or an allowlisted regex) is rewritten internally to another path of the
-- site or redirected. Applied in `position` order, first match wins, once per request on the
-- path the visitor asked for (see src/hosting/security/rewrite.rs).
CREATE TABLE domain_rewrite_rules (
    id bigserial PRIMARY KEY,
    domain_id bigint NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    position integer NOT NULL CHECK (position >= 0),
    match_kind text NOT NULL CHECK (match_kind IN ('exact', 'prefix', 'regex')),
    pattern text NOT NULL CHECK (length(pattern) BETWEEN 1 AND 256),
    action text NOT NULL CHECK (action IN ('rewrite', 'redirect')),
    target text NOT NULL CHECK (length(target) BETWEEN 1 AND 512),
    status smallint CHECK (status IN (301, 302, 307, 308)),
    keep_query boolean NOT NULL DEFAULT true,
    -- Where the rule came from: '' (made here) or the imported file and line.
    note text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((action = 'redirect') = (status IS NOT NULL)),
    UNIQUE (domain_id, match_kind, pattern)
);

CREATE INDEX domain_rewrite_rules_order ON domain_rewrite_rules (domain_id, position, id);
