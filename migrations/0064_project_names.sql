-- The platform owner's own projects can go by a name ("Bungoo") instead of a domain; NULL = the
-- project goes by its domain, as before. Such a project keeps a private, never changing name in
-- `domain` (`bungoo.metrial.internal`): it names the home folder, whatever address it has.
ALTER TABLE subscriptions ADD COLUMN name TEXT;
CREATE UNIQUE INDEX subscriptions_name_key ON subscriptions (lower(name));

-- What the site's units, releases, logs and vhost file are named after when that is no longer
-- its current name: a project that got (or changed) its address keeps everything running.
-- NULL = the name itself, as before.
ALTER TABLE domains ADD COLUMN site_key TEXT;
