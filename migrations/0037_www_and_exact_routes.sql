-- 1. `www.<name>` only for registrable (apex) domains. Until now every main domain (and every
-- added domain but subdomains) served `www.` too, also hosts like `app.example.com` whose
-- `www.` has no DNS record, so their Let's Encrypt order failed. Same rule as
-- `src/hosting/apex.rs` (the suffix list is kept in sync by a unit test). A domain whose
-- certificate already covers `www.` (or is a wildcard) keeps it: that name evidently works.
WITH suffixes(list) AS (SELECT ARRAY[
    'com.tr', 'net.tr', 'org.tr', 'gen.tr', 'biz.tr', 'info.tr', 'web.tr', 'av.tr', 'bel.tr', 'dr.tr',
    'edu.tr', 'gov.tr', 'k12.tr', 'name.tr', 'pol.tr', 'tel.tr', 'tsk.tr', 'tv.tr', 'kep.tr', 'bbs.tr',
    'co.uk', 'org.uk', 'me.uk', 'ltd.uk', 'plc.uk', 'net.uk', 'ac.uk', 'gov.uk', 'sch.uk', 'com.au',
    'net.au', 'org.au', 'edu.au', 'gov.au', 'id.au', 'co.nz', 'net.nz', 'org.nz', 'co.jp', 'ne.jp',
    'or.jp', 'ac.jp', 'go.jp', 'co.kr', 'or.kr', 'com.cn', 'net.cn', 'org.cn', 'com.hk', 'com.tw',
    'com.sg', 'com.my', 'co.id', 'com.ph', 'com.vn', 'co.th', 'co.in', 'net.in', 'org.in', 'com.pk',
    'co.il', 'com.sa', 'com.eg', 'co.za', 'org.za', 'com.ng', 'co.ke', 'com.br', 'net.br', 'org.br',
    'com.ar', 'com.mx', 'com.co', 'com.pe', 'com.ua', 'com.pl', 'net.pl', 'co.at', 'or.at', 'com.cy',
    'com.gr', 'com.es', 'com.pt', 'co.ro', 'com.ro'
]::text[])
UPDATE domains d SET www = false
FROM suffixes s
WHERE d.www
  AND NOT (
        (array_length(string_to_array(d.name, '.'), 1) = 2 AND d.name <> ALL (s.list))
     OR (array_length(string_to_array(d.name, '.'), 1) = 3
         AND substring(d.name from '[^.]+\.[^.]+$') = ANY (s.list))
  )
  AND NOT EXISTS (
        SELECT 1 FROM certificates c
        WHERE c.domain_id = d.id AND (c.wildcard OR ('www.' || d.name) = ANY (c.names))
  );

-- 2. Exact path routes (`location = /health`) and prefixes without a trailing slash (`/api`
-- serves `/api` and `/api/...`, not `/apiary`).
ALTER TABLE site_routes ADD COLUMN exact BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE site_routes DROP CONSTRAINT site_routes_path_check;
ALTER TABLE site_routes ADD CONSTRAINT site_routes_path_check
    CHECK (path ~ '^/[^/]' AND length(path) <= 100 AND NOT (exact AND strip_prefix));
