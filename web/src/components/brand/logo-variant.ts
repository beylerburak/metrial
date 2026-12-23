import { useSyncExternalStore } from "react"

export const LOGO_VARIANTS = ["ticks", "scale", "ruler"] as const
export type LogoVariant = (typeof LOGO_VARIANTS)[number]

const EVENT = "metrial:logo"

function read(): LogoVariant {
  const value = document.documentElement.dataset.logo
  return LOGO_VARIANTS.find((v) => v === value) ?? "ticks"
}

/** Design preview only (`src/dev`): switches the mark on the running page. */
export function setLogoVariant(variant: LogoVariant) {
  document.documentElement.dataset.logo = variant
  window.dispatchEvent(new Event(EVENT))
}

export function useLogoVariant(): LogoVariant {
  return useSyncExternalStore((notify) => {
    window.addEventListener(EVENT, notify)
    return () => window.removeEventListener(EVENT, notify)
  }, read)
}
