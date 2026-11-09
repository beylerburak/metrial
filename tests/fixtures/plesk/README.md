# Plesk fixtures

Output of the read-only scripts in `src/core/import/sources/plesk/script.rs`, used by the parser
tests in `src/core/import/sources/plesk/mod.rs`.

- `discovery.txt`, `inventory-wordpress.txt`, `inventory-small.txt`, `inventory-mail-only.txt`:
  recorded from a real Plesk Obsidian 18.0.79 (AlmaLinux 8) with the scripts' plan mode (no
  secrets), then anonymized: domains -> `*.example`, customers -> `customerN`/`Customer N`/
  `customerN@example.net`, phones removed, personal mailbox names -> `boxN`, system users ->
  `sysuserN`. The certificate is Plesk's stock self-signed default certificate.
- `inventory-rich.txt`: synthetic, written by hand to cover what the real server does not have
  (additional domains, subdomains, aliases, mail aliases, forwarders, auto-replies, catch-all,
  cron, PHP settings, a certificate with its key, `mail_auth_view` passwords) and hostile values
  (paths outside the home, bad names, a crontab line that tries to start a section). The key and
  certificate were generated for the fixture; the password is fake.
- `discovery.txt` has one hand-written row, `admin.example`, owned by the Plesk administrator
  (the trailing `1` column); the recorded rows predate that column and parse as customer-owned.
- `mailpw-truncated.txt`: synthetic `@@mailpw` section in which `mail_auth_view` cut a long
  address to its column width (seen on a live Plesk Obsidian move); the passwords are fake.
