# TLS engine integration

All APIs are exported from `hosting::tls`. No DB, HTTP, CLI, MCP, scheduler or
nginx reload is performed by issuance/upload.

```rust
async fn issue(cfg: &HostingConfig, request: &IssueRequest) -> Result<StoredCertificate, TlsError>;
fn upload(cfg: &HostingConfig, domain: &str, include_www: bool, key: &str, chain: &str, now: i64) -> Result<StoredCertificate, TlsError>;
fn leaf_info(chain: &str) -> Option<(Vec<String>, i64, String)>; // SANs, expiry, issuer
fn name_covered(names: &[String], domain: &str) -> bool;          // wildcard-aware
fn needs_renewal(info: &CertificateInfo, now: i64) -> bool;
fn render_vhost(v: &Vhost<'_>, state: &Path, cert: Option<&StoredCertificate>, options: &TlsOptions, suspended: bool) -> Result<String, TlsError>;
```

- `METRIAL_TLS_DIR` / `HostingConfig.tls_dir`: default `var/tls`, **panel-owned,
  outside subscription homes**, never writable by customers. Directory is 0755
  for challenge traversal, account files/private keys 0600, domain directories 0700.
  nginx master must have permission to read the keys (normally root).
- `METRIAL_ACME_DIRECTORY_URL` / `HostingConfig.acme_directory_url`: defaults to
  Let's Encrypt production; `LE_STAGING` is exported. `IssueRequest.ca_root` adds
  a private CA trust anchor; it never disables TLS verification. Issuance agrees
  to the selected CA's terms; expose that agreement in the adapter's setup flow.
- First render/apply an HTTP-only vhost and reload nginx. Port 80 must be publicly
  reachable for domain and optional www. All renderers reserve HTTP-01 outside
  the customer's docroot, including suspended sites. Then call `issue`.
- `StoredCertificate`, `CertificateInfo`, `IssueRequest` and `TlsOptions` are serde
  types. Persist returned paths, expiry and options in core's chosen data model;
  never serialize private key contents into API responses or action logs.
- Render/apply/test/reload the new config **before** committing the selected
  certificate in core. Roll back selection/config on failure. Each store writes
  an immutable generation; caller retires obsolete generations only after a
  successful reload. Upload accepts private/self-signed CAs: it validates chain
  consistency, validity and domain coverage, not browser trust.
- Uploads take PEM as it comes (`pem::normalize`): key and chain may be one bundle, in any
  order, with CSR blocks, text or unrelated certificates. The key, the leaf matching it and
  the chain ordered by issuer from the leaf are picked; the rest is dropped and the stored
  generation holds only `privkey.pem` + ordered `fullchain.pem`. Still refused: no key, a key
  of no certificate, several keys each with their own certificate, expired/not yet valid,
  requested names not covered. `CertificateInfo.domains` is always the leaf's actual SAN list
  (wildcards included), also for ACME certificates; decide coverage with `name_covered`. The
  site helper re-reads the SANs from the stored chain before rendering a vhost, so older
  records with requested names still render correctly.
- HTTP/2 requires nginx >= 1.25.1. HTTP/3 is opt-in and requires http_v3_module.
  No `reuseport` is emitted, avoiding duplicate socket-option definitions when
  multiple vhosts share 443; do not add it separately to every vhost.
- DNS-01 waits until the zone's authoritative name servers show the TXT records
  (`dnsq`). Only address families the host can route to are queried, IPv4 first, so
  an IPv4-only server skips the name servers' IPv6 addresses; NS/address lookups and
  queries time out. A name server none of whose reachable addresses answers does not
  block; one that answers without the value does.
- Mutations use a state-directory advisory lock. Busy state returns `TlsError`
  immediately; scheduler/core may retry later. Challenge files are removed on
  success, errors and cancellation. After process death, stale random challenge
  files can be removed by maintenance while no issuance is running.
- Scheduler calls `needs_renewal` using current Unix seconds (threshold strictly
  less than 30 days), then `issue`. Route all mutations through the same core
  actions for HTTP/UI, CLI and MCP, with authorization and success/failure logging.
  Suspension/resume must pass the saved cert/options and the subscription status
  to `render_vhost`; the existing lifecycle adapters are intentionally unwired.

Verification: `cargo test`; `scripts/test-tls.sh` creates only `mt-tls-*`
containers/network and removes them on exit. The Docker test uses real HTTP-01
validation, restores an account, checks permissions/cleanup, runs `nginx -t`
for generated HTTP, HTTP/2 and multi-vhost HTTP/3 configurations, and verifies
HTTPS with the Pebble issuer trust anchor, www, redirects, HSTS and suspension.
