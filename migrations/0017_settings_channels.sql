-- Panel settings (public URL, ACME email, outbound SMTP) and notification channels.

-- One row per overridden setting; secret values are stored encrypted (`enc:v1:...`).
CREATE TABLE panel_settings (
    key        text PRIMARY KEY,
    value      text NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);

-- Where panel notifications are delivered besides the header bell. `config` holds the
-- kind-specific fields; secret fields (webhook secret, Telegram bot token) are encrypted.
CREATE TABLE notification_channels (
    id         bigserial PRIMARY KEY,
    name       text NOT NULL UNIQUE,
    kind       text NOT NULL CHECK (kind IN ('email', 'webhook', 'telegram')),
    enabled    boolean NOT NULL DEFAULT true,
    config     jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now()
);

-- One row per (notification, channel): a notification is delivered to a channel once.
CREATE TABLE notification_deliveries (
    notification_id bigint NOT NULL REFERENCES notifications (id) ON DELETE CASCADE,
    channel_id      bigint NOT NULL REFERENCES notification_channels (id) ON DELETE CASCADE,
    delivered_at    timestamptz,
    error           text,
    attempts        integer NOT NULL DEFAULT 0,
    PRIMARY KEY (notification_id, channel_id)
);
