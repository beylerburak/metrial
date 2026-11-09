-- Git deploy build step: optional command run in the working copy, the folder that is
-- published into httpdocs afterwards, and the build environment.
-- build_env: [{"key": "API_URL", "value": "...", "secret": false}, ...]. Secret values are
-- never returned by the API and are masked in deployment logs.
ALTER TABLE git_repos
    ADD COLUMN build_command TEXT
        CHECK (build_command IS NULL OR length(build_command) BETWEEN 1 AND 2000),
    ADD COLUMN publish_dir TEXT NOT NULL DEFAULT '.'
        CHECK (length(publish_dir) BETWEEN 1 AND 200),
    ADD COLUMN build_env JSONB NOT NULL DEFAULT '[]'::jsonb;
