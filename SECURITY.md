# Security policy

metrial runs as part of a server's control plane, so security reports are taken seriously.

## Reporting a vulnerability

**Please do not open a public issue for security problems.**

Report vulnerabilities privately through GitHub Security Advisories: open the repository's
**Security** tab and choose **Report a vulnerability**. Include:

- the affected version or commit,
- the steps to reproduce, and a proof of concept if you have one,
- the impact you expect (for example privilege escalation, path traversal, cross-tenant access).

You will get an acknowledgement within a few days. We will keep you informed while the issue is
investigated and fixed, and credit you in the advisory unless you prefer otherwise. Please give
us reasonable time to release a fix before disclosing the issue publicly.

## Supported versions

metrial is in early development. Security fixes are made on the `main` branch and included in
the next release; older releases are not patched.

## Scope

In scope: the metrial binary (web UI, HTTP API, CLI, MCP server, privileged helper), the
installer and setup scripts in `scripts/`, and the configuration they generate.

Out of scope: vulnerabilities in third-party software metrial installs (nginx, PHP, Postfix,
Dovecot, Roundcube and so on) unless metrial configures it insecurely, and issues that require
an already compromised administrator account.

The security model is described in [docs/security.md](docs/security.md) and
[docs/privilege-separation.md](docs/privilege-separation.md).
