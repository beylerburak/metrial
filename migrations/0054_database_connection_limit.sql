-- Per-database connection limit of the database account (PostgreSQL CONNECTION LIMIT,
-- MariaDB MAX_USER_CONNECTIONS). Admins and staff may raise it for one database (a Node app
-- with several pools); the startup enforcement applies this stored value, not a constant.
ALTER TABLE databases
    ADD COLUMN connection_limit INTEGER NOT NULL DEFAULT 20
        CHECK (connection_limit BETWEEN 1 AND 500);
