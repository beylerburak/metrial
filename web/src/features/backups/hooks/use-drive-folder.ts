import { useMutation, useQueryClient } from "@tanstack/react-query"

import { actionsQueryKey } from "@/features/activity"

import { getPickerToken, updateDestination } from "../api"
import { pickDriveFolder } from "../lib/google-picker"
import type { Destination } from "../types"
import { destinationsQueryKey } from "./use-destinations"

/**
 * Waits until no modal (side peek, dialog) blocks the page: Radix sets `pointer-events: none`
 * on the body while one is open, which would also block the Picker's own dialog.
 */
async function pageUnblocked(timeoutMs = 1500) {
  const start = Date.now()
  while (
    document.body.style.pointerEvents === "none" &&
    Date.now() - start < timeoutMs
  ) {
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
}

/**
 * Choose a Drive destination's parent folder with the Google Picker, then save it. Resolves with
 * the saved destination, or null when the picker was cancelled. Open it with no peek or dialog
 * in front (the caller closes its peek first).
 */
export function useChooseDriveFolder() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (d: Destination) => {
      const session = await getPickerToken(d.id)
      await pageUnblocked()
      const folder = await pickDriveFolder(session)
      if (!folder) return null
      return updateDestination(d.id, { folder_id: folder.id })
    },
    onSettled: async () => {
      await client.invalidateQueries({ queryKey: destinationsQueryKey })
      await client.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}
