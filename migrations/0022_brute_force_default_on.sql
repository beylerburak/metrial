-- Brute-force protection is on by default (like Fail2Ban on Plesk): a fresh server gets SSH and
-- mail password guessing within minutes. Same threshold, window, ban time and empty allowlist.
ALTER TABLE security_settings ALTER COLUMN brute_force SET DEFAULT
    '{"enabled":true,"threshold":5,"window_seconds":300,"ban_seconds":3600,"allowlist":[]}';
-- Only a row that still holds the exact, untouched old default is switched (jsonb equality ignores
-- key order); a row an administrator changed in any way stays as it is.
UPDATE security_settings
   SET brute_force = '{"enabled":true,"threshold":5,"window_seconds":300,"ban_seconds":3600,"allowlist":[]}'
 WHERE brute_force = '{"enabled":false,"threshold":5,"window_seconds":300,"ban_seconds":3600,"allowlist":[]}'::jsonb;
