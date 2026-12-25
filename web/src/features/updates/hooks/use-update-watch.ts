import { useEffect } from "react"
import { useNavigate } from "react-router"
import { toast } from "sonner"

import { useLocalizedPath, useMessages } from "@/i18n"
import { reloadIfNewBuild } from "@/lib/use-fresh-build"

import { updatesMessages } from "../messages"
import type { UpdatesView } from "../types"

/** The version this tab saw being installed; survives the reload that follows. */
const WATCHED = "metrial:update-watch"
/** Set before that reload, so it happens at most once. */
const RELOADED = "metrial:update-reloaded"

function forget() {
  sessionStorage.removeItem(WATCHED)
  sessionStorage.removeItem(RELOADED)
}

/**
 * Follows an update this tab saw running: when it has succeeded, reloads onto the new panel
 * version and then says so once. Mounted once, in the app header.
 */
export function useUpdateWatch(view: UpdatesView | undefined) {
  const t = useMessages(updatesMessages)
  const navigate = useNavigate()
  const localize = useLocalizedPath()

  useEffect(() => {
    if (!view) return
    const { run, current } = view
    if (run?.state === "running") {
      sessionStorage.setItem(WATCHED, run.version)
      return
    }
    const version = sessionStorage.getItem(WATCHED)
    if (!version) return
    const succeeded =
      current.version === version ||
      (run?.state === "succeeded" && run.version === version)
    if (!succeeded) {
      forget()
      return
    }
    const finish = async () => {
      if (!sessionStorage.getItem(RELOADED)) {
        sessionStorage.setItem(RELOADED, "1")
        if (await reloadIfNewBuild()) return
      }
      forget()
      toast.success(t.updatedToast(version), {
        id: `updated-${version}`,
        duration: 10_000,
        action: {
          label: t.whatsNew,
          onClick: () => void navigate(localize("/settings/updates")),
        },
      })
    }
    void finish()
  }, [view, t, navigate, localize])
}
