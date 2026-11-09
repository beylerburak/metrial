-- Optional per-site MemoryMax of a node app (and of each of its extra processes), on top of the
-- subscription slice. The container runtime keeps its own limit in site_containers.memory_mb.
ALTER TABLE site_runtimes ADD COLUMN memory_mb INTEGER
    CHECK (memory_mb IS NULL OR memory_mb BETWEEN 16 AND 1048576);
