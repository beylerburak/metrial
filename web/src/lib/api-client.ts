/** `{ error, code, field?, limit? }` as the server sends it. */
export type ApiErrorBody = {
  error?: string
  /** Stable machine-readable code, e.g. `invalid_email` or `subscription_not_found`. */
  code?: string
  /** The input field the error is about. */
  field?: string
  /** The number in the message (a plan limit, a size). */
  limit?: number
  /** Named values of the message (host names, error details), for parameterized texts. */
  params?: Record<string, string>
  /** Seconds until a rate-limited request may be retried (`too_many_attempts`). */
  retry_after?: number
}

export class ApiError extends Error {
  readonly status: number
  readonly code?: string
  readonly field?: string
  readonly limit?: number
  readonly params?: Record<string, string>
  readonly retryAfter?: number

  constructor(status: number, message: string, body: ApiErrorBody = {}) {
    super(message)
    this.name = "ApiError"
    this.status = status
    this.code = body.code
    this.field = body.field
    this.limit = body.limit
    this.params = body.params
    this.retryAfter = body.retry_after
  }
}

type RequestOptions = {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
  body?: unknown
}

export async function apiRequest<T>(
  path: string,
  { method = "GET", body }: RequestOptions = {}
): Promise<T> {
  const response = await fetch(`/api${path}`, {
    method,
    credentials: "same-origin",
    headers:
      body === undefined ? undefined : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  })

  if (!response.ok) {
    const body = await readErrorBody(response)
    throw new ApiError(response.status, body.error ?? response.statusText, body)
  }

  if (response.status === 204) {
    return undefined as T
  }

  return (await response.json()) as T
}

async function readErrorBody(response: Response): Promise<ApiErrorBody> {
  try {
    return (await response.json()) as ApiErrorBody
  } catch {
    return {}
  }
}

/** 4xx answers are final; retrying them only delays the error. */
export function isClientError(error: unknown): boolean {
  return error instanceof ApiError && error.status >= 400 && error.status < 500
}

export function isUnauthorized(error: unknown): boolean {
  return error instanceof ApiError && error.status === 401
}
