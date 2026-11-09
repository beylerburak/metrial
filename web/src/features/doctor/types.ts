export type CheckStatus = "pass" | "warn" | "fail"

export type DoctorCheck = {
  /** Stable id, e.g. `nginx.config`. */
  id: string
  status: CheckStatus
  message: string
  /** What to do about a warning or failure. */
  hint: string | null
  /** Stable message key the UI translates (`panel.secure_cookie.ok`). */
  key?: string
  /** The dynamic values of the message and hint. */
  params?: Record<string, string>
}

export type DoctorReport = {
  checks: DoctorCheck[]
  pass: number
  warn: number
  fail: number
  /** No check failed. */
  ok: boolean
}
