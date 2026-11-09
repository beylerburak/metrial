import type { Certificate } from "./types"

const DAY = 24 * 60 * 60 * 1000

export type CertificateState = "valid" | "soon" | "expired" | "failed"

/** Same rule as the server's renewal: under 30 days left is "soon". */
export function certificateState(
  cert: Pick<Certificate, "expires_at" | "last_renewal_error">,
  now = Date.now()
): CertificateState {
  const left = Date.parse(cert.expires_at) - now
  if (left <= 0) return "expired"
  if (cert.last_renewal_error) return "failed"
  if (left < 30 * DAY) return "soon"
  return "valid"
}
