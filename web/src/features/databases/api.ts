import type { Locale } from "@/i18n"
import { ApiError, apiRequest, type ApiErrorBody } from "@/lib/api-client"

import type {
  AdminerLink,
  AdminerStatus,
  Database,
  DatabaseCredentials,
  DatabaseEngine,
  DatabaseExtension,
  ExtensionName,
  ClearedDatabaseServer,
  DatabaseServer,
  DatabaseServerCheck,
  DatabaseServerInput,
  EngineStatus,
  NewDatabase,
  SavedDatabaseServer,
} from "./types"

export const databasesQueryKey = ["databases"] as const

export const subscriptionDatabasesQueryKey = (subscriptionId: number) =>
  [...databasesQueryKey, "subscription", subscriptionId] as const

export const databaseEnginesQueryKey = ["database-engines"] as const

export function fetchDatabaseEngines(): Promise<EngineStatus[]> {
  return apiRequest<EngineStatus[]>("/database-engines")
}

export function fetchAllDatabases(): Promise<Database[]> {
  return apiRequest<Database[]>("/databases")
}

export function fetchDatabases(subscriptionId: number): Promise<Database[]> {
  return apiRequest<Database[]>(`/subscriptions/${subscriptionId}/databases`)
}

export function createDatabase(
  subscriptionId: number,
  database: NewDatabase
): Promise<DatabaseCredentials> {
  return apiRequest<DatabaseCredentials>(
    `/subscriptions/${subscriptionId}/databases`,
    { method: "POST", body: database }
  )
}

export function changeDatabasePassword(
  id: number
): Promise<DatabaseCredentials> {
  return apiRequest<DatabaseCredentials>(`/databases/${id}/password`, {
    method: "POST",
  })
}

/** Drops the database; `confirm` must equal its name. */
export function deleteDatabase(id: number, confirm: string): Promise<void> {
  return apiRequest<void>(`/databases/${id}`, {
    method: "DELETE",
    body: { confirm },
  })
}

/** Download URL of the SQL dump (streamed by the server). */
export function databaseExportUrl(id: number): string {
  return `/api/databases/${id}/export`
}

/** Uploads an SQL file as the raw request body; the password goes in a header. */
export async function importDatabase(
  id: number,
  file: File,
  password: string
): Promise<Database> {
  const response = await fetch(`/api/databases/${id}/import`, {
    method: "POST",
    credentials: "same-origin",
    headers: {
      "Content-Type": "application/sql",
      "X-Database-Password": password,
    },
    body: file,
  })
  if (!response.ok) {
    let body: ApiErrorBody = {}
    try {
      body = (await response.json()) as ApiErrorBody
    } catch {
      // Not JSON: keep the status text.
    }
    throw new ApiError(response.status, body.error ?? response.statusText, body)
  }
  return (await response.json()) as Database
}

export const databaseServersQueryKey = ["database-servers"] as const

export function fetchDatabaseServers(): Promise<DatabaseServer[]> {
  return apiRequest<DatabaseServer[]>("/database-servers")
}

/**
 * Tests the connection first; the server refuses to save one that does not connect, and
 * another host/port while customer databases exist (`409 database_server_in_use`) unless
 * `force`.
 */
export function saveDatabaseServer(
  engine: DatabaseEngine,
  input: DatabaseServerInput
): Promise<SavedDatabaseServer> {
  return apiRequest<SavedDatabaseServer>(`/database-servers/${engine}`, {
    method: "PUT",
    body: input,
  })
}

export const databaseServerCheckQueryKey = (
  engine: DatabaseEngine,
  host: string,
  port: number
) => [...databaseServersQueryKey, "check", engine, host, port] as const

/** What saving `host:port` would leave behind; changes nothing. */
export function checkDatabaseServer(
  engine: DatabaseEngine,
  host: string,
  port: number
): Promise<DatabaseServerCheck> {
  return apiRequest<DatabaseServerCheck>(`/database-servers/${engine}/check`, {
    method: "POST",
    body: { host, port },
  })
}

/** Tests the saved (or environment) configuration. */
export function testDatabaseServer(
  engine: DatabaseEngine
): Promise<DatabaseServer> {
  return apiRequest<DatabaseServer>(`/database-servers/${engine}/test`, {
    method: "POST",
  })
}

/** `force` allows falling back to an environment server at another address. */
export function clearDatabaseServer(
  engine: DatabaseEngine,
  force = false
): Promise<ClearedDatabaseServer> {
  return apiRequest<ClearedDatabaseServer>(
    `/database-servers/${engine}${force ? "?force=true" : ""}`,
    { method: "DELETE" }
  )
}

export const adminerStatusQueryKey = ["adminer"] as const

export function fetchAdminerStatus(): Promise<AdminerStatus> {
  return apiRequest<AdminerStatus>("/adminer")
}

/** Creates a temporary account and a one-time link that logs in to this database only. */
export function openInAdminer(id: number, lang: Locale): Promise<AdminerLink> {
  return apiRequest<AdminerLink>(`/databases/${id}/adminer`, {
    method: "POST",
    body: { lang },
  })
}

export const databaseExtensionsQueryKey = (id: number) =>
  [...databasesQueryKey, id, "extensions"] as const

export function fetchDatabaseExtensions(
  id: number
): Promise<DatabaseExtension[]> {
  return apiRequest<DatabaseExtension[]>(`/databases/${id}/extensions`)
}

export function enableDatabaseExtension(
  id: number,
  name: ExtensionName
): Promise<DatabaseExtension> {
  return apiRequest<DatabaseExtension>(`/databases/${id}/extensions`, {
    method: "POST",
    body: { name },
  })
}

/** Refused (409) while columns, indexes or functions use the extension. */
export function disableDatabaseExtension(
  id: number,
  name: ExtensionName
): Promise<DatabaseExtension> {
  return apiRequest<DatabaseExtension>(
    `/databases/${id}/extensions/${encodeURIComponent(name)}`,
    { method: "DELETE", body: { confirm: true } }
  )
}
