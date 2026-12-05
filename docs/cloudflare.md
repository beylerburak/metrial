# Sites behind Cloudflare

A site whose DNS record is proxied by Cloudflare (orange cloud) is reached through Cloudflare's
edge: nginx sees Cloudflare's addresses, the A record shows Cloudflare, and Let's Encrypt's HTTP-01
request goes through Cloudflare's settings. metrial handles all three.

## Visitor IP

One server-wide nginx file, `/etc/nginx/conf.d/metrial-realip.conf` (http context, written by the
root helper, `nginx -t` + reload, the previous file restored on failure):

```
set_real_ip_from 173.245.48.0/20;   # ... every Cloudflare range, IPv4 and IPv6
real_ip_header CF-Connecting-IP;
```

nginx's realip module replaces `$remote_addr` with `CF-Connecting-IP` **only** when the TCP peer
is inside one of these ranges; never `real_ip_recursive`. So site access logs, PHP `REMOTE_ADDR`
(and WordPress, rate limits, `$remote_addr` in `X-Forwarded-For`/`X-Real-IP` for Node apps) see the
visitor, and a client that is not Cloudflare cannot choose its address. The panel itself never
reads `CF-Connecting-IP`: it believes only `X-Forwarded-For` from its trusted proxy (nginx on
loopback with the proxy secret, `src/auth/client_ip.rs`), where nginx has already resolved the
visitor the same way.

The ranges ship with the binary (`SHIPPED_V4/V6` in `src/hosting/cloudflare.rs`, from
cloudflare.com/ips-v4 and /ips-v6). A daily refresh (on by default) fetches the published lists;
a list replaces the last good one only when every entry is a canonical public CIDR of its family
(no host bits, no `0.0.0.0/0` or other prefix shorter than /8 (IPv4) or /16 (IPv6), no
private/loopback/link-local/documentation space, at most 100 per family). A refused or failed
fetch keeps the previous list and is shown as `refresh_error`. The helper validates the ranges
again before it renders the file, so the panel cannot make nginx trust a local or private peer.
The file is re-applied at every panel start (an upgrade may ship a newer list) and removed when the
restore is switched off.

`METRIAL_CLOUDFLARE_TEST_RANGES` (test only) adds ranges of any scope for both the helper's
file (marked `# test only`) and the panel's detection. Never set it on a real server.
`METRIAL_CLOUDFLARE_IPS_V4_URL` / `_V6_URL` override the list URLs (the list is still validated).

| Surface | |
|---|---|
| UI | Settings → Cloudflare |
| CLI | `metrial cloudflare show`, `set [--enabled on\|off] [--auto-refresh on\|off]`, `refresh`, `apply` |
| API | `GET/PUT /api/cloudflare`, `POST /api/cloudflare/refresh`, `POST /api/cloudflare/apply` (admin) |
| MCP | `cloudflare_show`, `cloudflare_set`, `cloudflare_refresh`, `cloudflare_apply` |
| Actions | `cloudflare.set`, `cloudflare.refresh`, `cloudflare.apply` (the startup apply and the daily refresh log only changes and failures) |
| Doctor | `nginx.cloudflare_realip`: file present and complete, nginx has the realip module |

## Detection

The DNS check (`GET /api/domains/:id/dns`, `metrial domain dns`) marks a domain **behind
Cloudflare** when every public name (the domain, `www.` when served) resolves and only to
Cloudflare addresses: status `cloudflare`, `behind_cloudflare: true`, records `cloudflare`
instead of `mismatch`. The answer is cached on `domains.behind_cloudflare` for the
domain list, the SSL badge and the certificate jobs.

## Let's Encrypt behind Cloudflare

If HTTP-01 cannot work for a proxied or private site, switch the domain to DNS-01 with a Cloudflare
DNS provider: `metrial ssl issue <domain> --challenge dns-01 --provider <id|name>` (admin/staff). It
is remembered for renewals and skips the reachability probe below.

HTTP-01 through Cloudflare works as long as the request for
`http://<name>/.well-known/acme-challenge/<token>` comes back with the file. The challenge location
is in the HTTP and the HTTPS server block of every vhost (also with force-HTTPS on, for webmail and
the panel's own host), ahead of rewrite and block rules, so it also
works when Cloudflare redirects to HTTPS in the Flexible or Full SSL mode. It fails with "Always
Use HTTPS" (or a redirect rule) plus Full (strict) while the origin only has a self-signed
certificate, with WAF/Bot Fight/Under Attack challenges, and with redirect rules to another host.

So before an order for a domain behind Cloudflare (issue, the hourly self-signed replacement and
the daily renewal), the panel runs a **reachability probe**: the helper writes a random file
`metrial-probe-<32 hex>` into the challenge folder (`Tls ProbePut`), the panel fetches it through
every public name the way Let's Encrypt does (plain HTTP first, redirects to ports 80/443 followed,
certificates not verified), and the helper deletes it (`Tls ProbeRemove`, only `metrial-probe-`
names). When the file does not come back, the panel asks this server directly for the same name
(loopback, the scheme the public request ended on): if nginx serves the file there, whatever answered
publicly is another server (`other_origin`), not a redirect problem. A failed probe stops the order before Let's Encrypt is asked (no rate-limit cost) with a
reason:

| Hint | Meaning |
|---|---|
| `unreachable` | no HTTP answer on port 80 |
| `cloudflare_challenge` | Cloudflare answered with a WAF/bot challenge (403/503 + `cf-mitigated`) |
| `cloudflare_origin_tls` | 525/526: redirected to HTTPS and Full (strict) rejected the origin certificate |
| `cloudflare_origin_down` | 520-524: Cloudflare cannot reach the origin |
| `redirect_rule` | redirected to another host |
| `always_https` | redirected to HTTPS and the file did not come back |
| `other_origin` | the file is served here, but the public request was answered by another server (the proxied record points elsewhere) |
| `other_server` | the file did not come back (another origin, a cache/rewrite rule) |

The probe is also its own action: `POST /api/domains/:id/ssl/probe`, `metrial ssl probe <domain>`
(exit 1 when unreachable), MCP `ssl_probe`, action `ssl.probe`, "Test reachability" in the SSL
peek (the web UI translates the hint). A failed probe in the hourly self-signed pass is kept on the
certificate (`last_renewal_error`) without an action-log entry; a failed renewal raises the
renewal-failed notification like any other.
