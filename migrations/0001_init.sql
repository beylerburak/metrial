CREATE TABLE plans (
    id            BIGSERIAL PRIMARY KEY,
    name          TEXT NOT NULL UNIQUE,
    disk_mb       INTEGER NOT NULL CHECK (disk_mb >= 0),
    traffic_mb    INTEGER NOT NULL CHECK (traffic_mb >= 0),
    max_domains   INTEGER NOT NULL CHECK (max_domains >= 0),
    max_databases INTEGER NOT NULL CHECK (max_databases >= 0),
    max_mailboxes INTEGER NOT NULL CHECK (max_mailboxes >= 0),
    php_version   TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE customers (
    id         BIGSERIAL PRIMARY KEY,
    name       TEXT NOT NULL,
    email      TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE subscriptions (
    id          BIGSERIAL PRIMARY KEY,
    customer_id BIGINT NOT NULL REFERENCES customers(id) ON DELETE RESTRICT,
    plan_id     BIGINT NOT NULL REFERENCES plans(id) ON DELETE RESTRICT,
    domain      TEXT NOT NULL UNIQUE,
    status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX subscriptions_customer_id_idx ON subscriptions(customer_id);
CREATE INDEX subscriptions_plan_id_idx ON subscriptions(plan_id);
