CREATE TABLE traffic_offsets (
 domain_id bigint PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
 inode text NOT NULL, position bigint NOT NULL CHECK(position >= 0)
);
CREATE TABLE traffic_hours (
 domain_id bigint NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
 hour timestamptz NOT NULL, data jsonb NOT NULL,
 PRIMARY KEY(domain_id, hour)
);
CREATE TABLE resource_samples (
 subscription_id bigint NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
 sampled_at timestamptz NOT NULL, cpu_percent double precision NOT NULL,
 memory_bytes bigint NOT NULL, cpu_usec bigint NOT NULL,
 PRIMARY KEY(subscription_id, sampled_at)
);
CREATE TABLE uptime_checks (
 domain_id bigint PRIMARY KEY REFERENCES domains(id) ON DELETE CASCADE,
 enabled boolean NOT NULL DEFAULT false, https boolean NOT NULL DEFAULT true,
 expected_status integer NOT NULL DEFAULT 200 CHECK(expected_status BETWEEN 100 AND 599),
 timeout_ms integer NOT NULL DEFAULT 5000 CHECK(timeout_ms BETWEEN 100 AND 30000),
 up boolean, checked_at timestamptz
);
CREATE TABLE uptime_results (
 domain_id bigint NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
 checked_at timestamptz NOT NULL, up boolean NOT NULL, status integer,
 response_ms bigint NOT NULL, PRIMARY KEY(domain_id, checked_at)
);

CREATE INDEX traffic_hours_retention_idx ON traffic_hours(hour);
CREATE INDEX resource_samples_retention_idx ON resource_samples(sampled_at);
CREATE INDEX uptime_results_retention_idx ON uptime_results(checked_at);
