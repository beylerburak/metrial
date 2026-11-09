import { useState } from "react"

/** A subscription or customer page the user opened, newest first in the store. */
export type RecentItem = {
  kind: "subscription" | "customer"
  id: number
  label: string
  detail: string | null
}

const STORAGE_KEY = "metrial.command-menu.recent"
const MAX_ITEMS = 5

function isRecentItem(value: unknown): value is RecentItem {
  if (!value || typeof value !== "object") return false
  const item = value as Record<string, unknown>
  return (
    (item.kind === "subscription" || item.kind === "customer") &&
    typeof item.id === "number" &&
    typeof item.label === "string" &&
    (item.detail === null || typeof item.detail === "string")
  )
}

export function readRecentItems(): RecentItem[] {
  try {
    const parsed: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "[]"
    )
    return Array.isArray(parsed)
      ? parsed.filter(isRecentItem).slice(0, MAX_ITEMS)
      : []
  } catch {
    return []
  }
}

/** Moves the item to the front of the list, keeping at most five. */
export function rememberRecentItem(item: RecentItem) {
  const rest = readRecentItems().filter(
    (entry) => entry.kind !== item.kind || entry.id !== item.id
  )
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify([item, ...rest].slice(0, MAX_ITEMS))
    )
  } catch {
    // Storage full or disabled: recents are a convenience only.
  }
}

/** The recent items as they were when the palette opened. */
export function useRecentItems(): RecentItem[] {
  const [items] = useState(readRecentItems)
  return items
}
