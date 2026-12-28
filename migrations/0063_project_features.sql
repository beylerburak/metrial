-- Which optional parts (mail, cron, ...) the platform owner's own project shows. NULL = never
-- chosen: everything shows, as before. Only what the panel shows; nothing on the server depends
-- on it (docs/hosting-model.md, "Features of a project").
ALTER TABLE subscriptions ADD COLUMN features TEXT[];
