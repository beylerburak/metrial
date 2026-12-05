export type DatabaseEngine = "mysql" | "postgres"

export type Database = {
  id: number
  subscription_id: number
  domain: string
  engine: DatabaseEngine
  name: string
  user: string
  /** `null` when the database server could not be asked. */
  size_bytes: number | null
  /** Simultaneous connections of the database account (1-500, default 20). */
  connection_limit: number
  created_at: string
}

/** Returned by create and password change; the password is shown only once. */
export type DatabaseCredentials = Database & { password: string }

export type EngineStatus = { engine: DatabaseEngine; enabled: boolean }

export type NewDatabase = { engine: DatabaseEngine; name: string }

export type DatabaseServerStatus = "ok" | "error" | "unconfigured"

/** One engine's database server as the panel sees it (admin only). */
export type DatabaseServer = {
  engine: DatabaseEngine
  configured: boolean
  /** Where the effective values come from; panel settings win over the server environment. */
  source: "settings" | "environment" | null
  host: string | null
  port: number | null
  admin_user: string | null
  status: DatabaseServerStatus
  error: string | null
  version: string | null
  /** Customer databases on this engine. */
  databases: number
  /** Those databases, by name. */
  customer_databases: ServerDatabase[]
}

/** A customer database of an engine. */
export type ServerDatabase = {
  name: string
  subscription_id: number
  domain: string
}

/** A customer database a forced server change left on the old server (`host:port`). */
export type LeftBehindDatabase = ServerDatabase & { server: string }

/**
 * `password` omitted keeps the saved one. `force` allows another host/port while customer
 * databases exist on the current server (they stay there).
 */
export type DatabaseServerInput = {
  host: string
  port: number
  admin_user: string
  password?: string
  force?: boolean
}

export type SavedDatabaseServer = DatabaseServer & {
  left_behind: LeftBehindDatabase[]
}

export type ClearedDatabaseServer = {
  cleared: DatabaseEngine
  left_behind: LeftBehindDatabase[]
}

/** Read-only preview of a server change. */
export type DatabaseServerCheck = {
  engine: DatabaseEngine
  /** The effective server now, `host:port`; `null` when none is configured. */
  current: string | null
  target: string
  changes_server: boolean
  /** The engine's customer databases; they stay on the current server if it changes. */
  databases: ServerDatabase[]
  /** A save to the target needs `force`. */
  needs_force: boolean
}

/** The database web UIs (phpMyAdmin for MariaDB, pgweb for PostgreSQL) as the server sees them. */
export type AdminerStatus = {
  /** The PHP pool for phpMyAdmin is set up on this server. */
  configured: boolean
  /** That pool is listening. */
  running: boolean
  /** phpMyAdmin is set up on this server. */
  phpmyadmin_configured: boolean
  /** phpMyAdmin's files are present. */
  phpmyadmin_installed: boolean
  phpmyadmin_version: string | null
  /** pgweb is set up on this server (it starts on demand). */
  pgweb_configured: boolean
  /** pgweb's binary is present. */
  pgweb_installed: boolean
  pgweb_version: string | null
  /** How long one "open in web UI" session lasts. */
  session_seconds: number
}

/** One-time link into a database web UI, logged in to exactly one database. */
export type AdminerLink = {
  /** Relative to `origin` when one is set, else to the panel's own origin. */
  path: string
  /** The database UI host (`https://db.example.com`) when phpMyAdmin and pgweb are served apart from the panel. */
  origin: string | null
  url: string
  expires_at: string
  database: string
  /** Which web UI the link opens. */
  ui: "phpmyadmin" | "pgweb"
}

/** PostgreSQL extensions a customer database may use (the server's allowlist). */
export type ExtensionName =
  "vector" | "pg_trgm" | "citext" | "uuid-ossp" | "pgcrypto" | "unaccent"

export type DatabaseExtension = {
  name: ExtensionName
  description: string
  /** The database server has it (e.g. pgvector's package is installed). */
  available: boolean
  installed: boolean
  /** Installed version, else the version enabling would install. */
  version: string | null
}
