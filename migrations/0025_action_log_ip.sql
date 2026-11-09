-- The client address of the request that caused an action (the real client behind the panel's
-- reverse proxy, see src/auth/client_ip.rs). NULL for the CLI, MCP over stdio, background work
-- and entries written before this column existed.
ALTER TABLE action_log ADD COLUMN ip INET;
