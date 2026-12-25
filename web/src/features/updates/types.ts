export type ReleaseState = "new" | "installed" | "older"

export type Release = {
  version: string
  /** `YYYY-MM-DD`. */
  date: string
  /** Markdown of the release's CHANGELOG section. */
  notes: string
  state: ReleaseState
}

export type UpdateRun = {
  version: string
  from: string
  state: "running" | "succeeded" | "failed"
  started_at: string
  finished_at: string | null
  error: string | null
}

export type UpdatesView = {
  check_enabled: boolean
  /** False in development mode: nothing can be installed. */
  can_install: boolean
  checked_at: string | null
  check_error: string | null
  current: { version: string; commit: string | null; built: string | null }
  latest: { version: string; date: string } | null
  available: boolean
  releases: Release[]
  run: UpdateRun | null
}
