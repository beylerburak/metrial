import { useEffect, useRef } from "react"
import { useLocation } from "react-router"

const CHECK_EVERY_MS = 5 * 60_000
const ENTRY = /\/assets\/index-[\w-]+\.js/

/** The entry script this tab runs; undefined on the dev server, whose entry has no hash. */
const running = [...document.scripts]
  .map((script) => script.src.match(ENTRY)?.[0])
  .find(Boolean)

async function hasNewBuild(): Promise<boolean> {
  if (!running) return false
  try {
    const response = await fetch("/", { cache: "no-store" })
    const served = response.ok && (await response.text()).match(ENTRY)?.[0]
    return !!served && served !== running
  } catch {
    return false
  }
}

/** Reloads right away if the server now serves another build; says whether it does. */
export async function reloadIfNewBuild(): Promise<boolean> {
  const fresh = await hasNewBuild()
  if (fresh) window.location.reload()
  return fresh
}

/**
 * Moves an open tab to the panel's new version after an upgrade. Checked when the tab is looked at
 * again and every few minutes; the reload waits for the next page change, so nothing being typed
 * is lost. A part of the old build that can no longer be loaded reloads right away.
 */
export function useFreshBuild() {
  const { pathname } = useLocation()
  const stale = useRef(false)

  useEffect(() => {
    let checkedAt = Date.now()
    const check = async () => {
      if (document.hidden || stale.current) return
      checkedAt = Date.now()
      stale.current = await hasNewBuild()
    }
    const onVisible = () => {
      if (Date.now() - checkedAt > 10_000) void check()
    }
    const onPreloadError = () => void reloadIfNewBuild()
    const timer = window.setInterval(check, CHECK_EVERY_MS)
    document.addEventListener("visibilitychange", onVisible)
    window.addEventListener("focus", onVisible)
    window.addEventListener("vite:preloadError", onPreloadError)
    return () => {
      window.clearInterval(timer)
      document.removeEventListener("visibilitychange", onVisible)
      window.removeEventListener("focus", onVisible)
      window.removeEventListener("vite:preloadError", onPreloadError)
    }
  }, [])

  useEffect(() => {
    if (stale.current) window.location.reload()
  }, [pathname])
}
