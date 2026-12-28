# Private domains

A private domain is served only over the server's private network (Tailscale). From the internet
the server does not know the name: no content, no redirect and no certificate that names it, the
same answer as an unknown host. It is meant for admin screens and internal tools.

Who may change it: whoever may change the domain (customers for their own). Making a private domain
public again asks for confirmation.

| Where | How |
|---|---|
| Web | Domains tab, the domain's SSL/TLS panel, **Access**; also a switch in **Add Domain** |
| CLI | `metrial domain private <domain> on\|off [--yes]`, `metrial domain add ... --private on` |
| API | `PUT /api/domains/{id}/private` `{"tailnet_only": true}` (`false` needs `"confirm": "<name>"`); `tailnet_only` in `POST /api/projects/{id}/domains` |
| MCP | `domain_private` (`confirm: true` to publish), `tailnet_only` in `domain_add` |
| Action log | `domain.private` |

## Tailscale connection

Administrators can see the connection state, tailnet name, server name and addresses in domain
**Access**, **Add Domain** and **Settings › General**. Devices allowed to reach the
server in this network can open private domains. Manage access to the server in Tailscale's
access controls. If Tailscale is missing or signed out, install it or run `tailscale up` and sign in.

The status is also available as `metrial server tailscale [--json]`, `GET /api/server/tailscale`
and MCP `server_tailscale`. The root helper reads a bounded `tailscale status --json` result and
returns only the connection state and this server's identity. Address detection for nginx is independent.

## Setting one up

1. Install Tailscale on the server (`tailscale up`). Without a Tailscale address a domain cannot be
   made private.
2. Make the domain private.
3. Point its DNS at the server's Tailscale address (the panel lists the records; a DNS-only record,
   not proxied through Cloudflare).
4. For a publicly trusted certificate use DNS-01 (`metrial ssl issue <domain> --challenge dns-01
   --provider <name>`, or a wildcard): Let's Encrypt cannot reach the site over HTTP. Such a
   certificate puts the name into public certificate transparency logs, so the name itself should
   say nothing. A temporary self-signed certificate works too.

## Publishing DNS records

An administrator can choose a configured DNS provider in the private domain's **Access** section
and select **Create DNS Records**. This explicit action creates the A and AAAA records for the
live Tailscale interface addresses. It covers the domain, its enabled www name and its extra hosts.
The provider must cover each name. Cloudflare records are DNS-only. Manual and TXT-only providers
cannot do this. Use a token with DNS write permission for the zones.

Existing matching DNS-only records are kept. If a name already has a different A, AAAA or CNAME,
including a proxied record, the operation stops before making any changes. Review the records
and confirm replacement. If the record set changes before confirmation, the panel asks for a fresh
review. If a provider fails during the write, the result lists confirmed creates and removals and
identifies the operation the provider did not confirm. Recheck DNS after a provider timeout.

| Where | How |
|---|---|
| CLI | `metrial domain private-dns <domain> [--provider <id\|name>] [--confirm <review>]` |
| API | `POST /api/domains/{id}/private-dns` with optional `provider_id` and `confirm` |
| MCP | `domain_private_dns` with `domain` and optional `provider_id` and `confirm` |
| Action log | `domain.private_dns` |

An omitted provider uses the domain's saved DNS provider. A conflict result contains `existing`,
`desired` and a `confirmation` value to pass as `confirm` after review. An `incomplete` result
contains `created`, `unchanged`, `removed` and `failed`.

## How nginx does it

nginx chooses among the server blocks of the address a connection arrived on. A private domain's
blocks `listen` on the Tailscale addresses only, so on every other address the name does not exist:
the request gets the catch-all page over HTTP and a refused TLS handshake over HTTPS and QUIC,
whatever its SNI, `Host` or forwarded headers say. No condition has to be right for that.

An address with its own `listen` lines has its own server list, so while a private domain exists
every other server block metrial manages (sites, the catch-all, the panel) also gets the Tailscale
`listen` lines, tagged `# metrial:tailnet`; public sites keep working over the tailnet. They go away
with the last private domain, and the configs are then byte for byte what they were.

nginx never binds a specific address while a wildcard listens on the same port
(`conf.d/metrial-tailnet.conf` makes sure one does), so it starts and reloads whether or not
Tailscale is up. If the address changes, the panel rewrites the lines within 5 minutes. The last
addresses seen are kept in `<nginx-sites>/.metrial-tailnet`.

Private blocks also refuse (`444`) every peer that is not in `100.64.0.0/10` or
`fd7a:115c:a1e0::/48`, or that is the server itself: code of another project on the server, or a
neighbour on the local network that routes the Tailscale address to the server. This looks at the
real TCP peer (`$realip_remote_addr`), never at a header.

Such a neighbour does not get as far as nginx: while a private domain exists, nft refuses web
connections to a Tailscale address that did not arrive on the interface holding it (chain `outside`
of `inet metrial_loopback`), so it sees no certificate either. The command line loads these rules,
and closes the app ports, as its command ends.

Only interfaces named `tailscale*` count. A provider's NAT can give the uplink an address from the
same `100.64.0.0/10` range.

Making a site private returns once nginx has stopped serving the public version: a reload answers
at once while the old workers go on for a moment, so metrial waits for them. What a visitor had
already opened (a running download, a WebSocket) ends on its own.

## What follows the setting

- Every name of the domain: `www.`, extra host names, its HTTP and HTTPS blocks, redirects,
  suspended and error pages. There is no HTTP/3 on a private domain.
- Domains serving the same files (aliases, the same or a nested document root) are private or
  public together.
- A redirect pointing at a private name becomes private with it, and stays private until published
  itself; it cannot be published while its target is private.
- A new domain that serves a private domain's files or redirects to it is private from the start.
- Refused on a private domain, with a message saying why: mail (`webmail.` and MX names are public),
  HTTP-01 certificates and the reachability probe, HTTP/3, the uptime check (switched off when the
  domain turns private). A project without a domain cannot be private.
- App ports (Node apps, extra processes, stack routes) of private domains are closed to every
  interface but loopback by nft, even with `loopback_isolation off`: an app may listen on all
  addresses whatever `HOST` says. Containers publish on `127.0.0.1` and PHP uses a unix socket.
- Backups carry the setting; a restore never makes a private domain public.

`metrial doctor` (`nginx.private`) fails when a private site exists on a server without a Tailscale
address, and warns when a vhost listens on an old address or when other nginx files listen on
port 80 or 443 (their blocks do not answer on the Tailscale address while a private domain exists).
It also warns about files in the site folder that cannot be read as text: they are left as they
are and never stop a change to another site. While one might be private, the tailnet listen lines
and the guard file stay.

## What it cannot close

- The server's own root, and anything that can make a connection look like it comes from another
  tailnet peer.
- Another local user connecting to the Tailscale address is refused at the HTTP level; the TLS
  handshake before that still shows the certificate, so the name can be learned from the server
  itself.
- A customer's own symlinks or code that serves a private site's files from a public domain of the
  same project: the rules compare document roots, not what programs read.
- Ports an app opens besides the one the panel assigned.
- A service of a stack exposed on both a private and a public domain is reachable through the public
  one.
- What was public before: certificate transparency logs, old DNS records, browsers' HSTS.
- Downgrading to a metrial release without private domains renders them public.
