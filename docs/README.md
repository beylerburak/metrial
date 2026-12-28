# metrial documentation

## Using metrial

- [Installing metrial on a server](install.md): installer options, first-run setup, `metrial doctor`
- [Updates](updates.md): the update check, installing releases, signing, rollback
- [Features](features.md): an overview of what the panel does
- [Hosting model](hosting-model.md): projects, users, runtimes per site
- [CLI reference](cli.md): every `metrial <noun> <verb>` command and the HTTP API
- [MCP server](mcp.md): running the panel from an MCP client
- [Email hosting](mail.md): Postfix, Dovecot, OpenDKIM, spam filtering, webmail
- [Git deploy](git-deploy.md): builds, releases, monorepos
- [Container capability tiers](container-tiers.md): containers and compose stacks
- [Sites behind Cloudflare](cloudflare.md)
- [Private domains](private-domains.md): served over Tailscale only
- [Project backups](backups.md), [backup destinations](backup-destinations.md),
  [server backup plans and disaster recovery](backup-plans.md),
  [Google Drive OAuth client](backups-google-drive.md)
- [Import from Plesk](import.md)
- [SFTP, SSH and terminal](shell-access.md)
- [Observability](observability.md)
- [Security](security.md) and [privilege separation](privilege-separation.md)

## Contributing

- [Principles](principles.md)
- [Architecture](architecture.md): one core, three adapters, and the checklist for new features
- [Development](development.md): running locally, checks, release build
- [UI conventions](ui.md)
