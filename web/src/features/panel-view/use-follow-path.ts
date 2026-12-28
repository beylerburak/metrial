import { useEffect } from "react"
import { useLocation } from "react-router"

import { useCurrentUser, useIsOperator } from "@/features/auth"

import { writeView } from "./store"
import { viewOfPath } from "./use-panel-view"

/**
 * Opening a page that belongs to one view moves the panel there, so the pages both views share
 * (overview, settings) stay in the view the user came from. Mounted once, by the workspace.
 */
export function useFollowPath() {
  const isOperator = useIsOperator()
  const userId = useCurrentUser().id
  const view = viewOfPath(useLocation().pathname)

  useEffect(() => {
    if (isOperator && view) writeView("choice", userId, view)
  }, [isOperator, userId, view])
}
