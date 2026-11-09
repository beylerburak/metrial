-- A subscription without a customer belongs to the platform owner (the admin), like Plesk's
-- admin-owned subscriptions. Customers and customer tokens never see these.
ALTER TABLE subscriptions ALTER COLUMN customer_id DROP NOT NULL;
