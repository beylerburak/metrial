-- Resumable uploads of the file manager. The staging file lives in the subscription home;
-- this row is the token the engine needs to continue, finish or cancel it.
CREATE TABLE file_uploads (
    -- Random `.metrial-files-<hex>` id handed out by the engine.
    id              TEXT PRIMARY KEY,
    subscription_id BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    -- Destination path relative to the subscription home.
    path            TEXT NOT NULL,
    -- Declared total size and bytes durably received so far.
    size            BIGINT NOT NULL CHECK (size >= 0),
    received        BIGINT NOT NULL DEFAULT 0 CHECK (received >= 0),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX file_uploads_subscription_idx ON file_uploads (subscription_id, updated_at);
