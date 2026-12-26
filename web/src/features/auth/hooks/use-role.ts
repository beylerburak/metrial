import type { Role } from "../types"
import { useSession } from "./use-session"

/** Effective role of the signed-in user (a customer while an admin impersonates one). */
export function useRole(): Role | undefined {
  return useSession().data?.role
}

/**
 * True for full admins only: server-wide settings, the team, deleting records. Admin-only
 * queries must not run for anyone else (the server answers 403), so gate them with this; it is
 * false until the session is known.
 */
export function useIsAdmin(): boolean {
  return useRole() === "admin"
}

/**
 * True for admins and staff: everyone who manages customers' hosting work. Use this for
 * "not a customer" checks; use `useIsAdmin` for what staff may not do.
 */
export function useIsOperator(): boolean {
  const role = useRole()
  return role === "admin" || role === "staff"
}

/**
 * True for staff on a `trusted` subscription (its containers may run as root): only admins
 * write there, staff see status.
 */
export function useTrustedReadOnly(effectiveTier: string | undefined): boolean {
  return useRole() === "staff" && effectiveTier === "trusted"
}
