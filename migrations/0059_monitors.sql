-- Threshold alerts per subscription: a metric that stays above a threshold for a duration
-- raises a notification (`monitor.firing`), and a second one when it is back (`monitor.resolved`).
CREATE TABLE monitors (
    id                BIGSERIAL PRIMARY KEY,
    subscription_id   BIGINT NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    metric            TEXT NOT NULL CHECK (metric IN (
        'cpu_percent', 'memory_percent', 'disk_percent', 'http_5xx_percent', 'uptime_down_minutes'
    )),
    threshold         DOUBLE PRECISION NOT NULL CHECK (threshold >= 0),
    duration_minutes  INTEGER NOT NULL CHECK (duration_minutes IN (5, 10, 15, 30, 60)),
    enabled           BOOLEAN NOT NULL DEFAULT true,
    state             TEXT NOT NULL DEFAULT 'ok' CHECK (state IN ('ok', 'firing', 'no_data')),
    firing_since      TIMESTAMPTZ,
    -- Disk only: since when the latest measurements stay above the threshold (the walk of a
    -- home is too heavy to repeat every minute, so "for N minutes" is counted across runs).
    pending_since     TIMESTAMPTZ,
    last_value        DOUBLE PRECISION,
    last_evaluated_at TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX monitors_subscription_idx ON monitors (subscription_id, id);
-- The evaluator reads the enabled ones every minute.
CREATE INDEX monitors_enabled_idx ON monitors (id) WHERE enabled;
