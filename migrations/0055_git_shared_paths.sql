ALTER TABLE site_git ADD COLUMN shared_paths TEXT[] NOT NULL DEFAULT '{}';

-- Keep the original configuration for each release so rollback can recreate its links.
ALTER TABLE deployments ADD COLUMN shared_paths TEXT[] NOT NULL DEFAULT '{}';
