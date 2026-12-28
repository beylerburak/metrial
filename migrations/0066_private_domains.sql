-- A private domain is served only over the server's private network (Tailscale): its vhost
-- listens on the Tailscale addresses alone, so on every other address nginx does not know the
-- name (docs/private-domains.md).
ALTER TABLE domains
    ADD COLUMN tailnet_only boolean NOT NULL DEFAULT false;
