-- Extra host names ("server aliases") of a served domain: the domain's vhost answers on them too,
-- with the original Host header passed on (to an app, a path route, PHP). Unique across all
-- domains, www names and extra names; the panel checks that under an advisory lock.
ALTER TABLE domains ADD COLUMN hosts TEXT[] NOT NULL DEFAULT '{}'
    CHECK (cardinality(hosts) <= 20);
CREATE INDEX domains_hosts_idx ON domains USING GIN (hosts);
