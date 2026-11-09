import { useEffect } from "react"

import { usePageTitle } from "./use-page-title"

/** Keeps the browser tab title in sync with the current page. */
export function useDocumentTitle() {
  const title = usePageTitle()
  useEffect(() => {
    document.title = title ? `${title} · Metrial` : "Metrial"
  }, [title])
}
