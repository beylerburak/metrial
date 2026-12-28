/**
 * The chosen view per user, kept in this browser like the theme. `own`: the projects, which have
 * no customer. `customers`: customers, their subscriptions and the plans.
 */
export type PanelView = "own" | "customers"

type Slot = "choice" | "default"

const listeners = new Set<() => void>()
const key = (slot: Slot, userId: number) => `metrial.view.${slot}.${userId}`

export function subscribe(listener: () => void) {
  listeners.add(listener)
  // Another tab changed it.
  window.addEventListener("storage", listener)
  return () => {
    listeners.delete(listener)
    window.removeEventListener("storage", listener)
  }
}

export function readView(slot: Slot, userId: number): PanelView | null {
  try {
    const value = localStorage.getItem(key(slot, userId))
    return value === "own" || value === "customers" ? value : null
  } catch {
    return null
  }
}

export function writeView(slot: Slot, userId: number, view: PanelView) {
  try {
    localStorage.setItem(key(slot, userId), view)
  } catch {
    // Storage disabled: the default view stays.
  }
  listeners.forEach((listener) => listener())
}
