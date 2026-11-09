import { useSession } from "./use-session"

/** Effective role of the signed-in user (a customer while an admin impersonates one). */
export function useRole(): "admin" | "customer" | undefined {
  return useSession().data?.role
}

/**
 * True for admins. Admin-only queries must not run for customers (the server answers 403),
 * so gate them with this; it is false until the session is known.
 */
export function useIsAdmin(): boolean {
  return useRole() === "admin"
}
