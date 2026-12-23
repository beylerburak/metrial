import { useState } from "react"

import {
  LOGO_VARIANTS,
  setLogoVariant,
  type LogoVariant,
} from "@/components/brand/logo-variant"
import { Button } from "@/components/ui/button"
import { SegmentedControl } from "@/components/shared/segmented-control"

/**
 * Development only: switches font and mark on the running panel so they can be compared on real
 * pages. Never part of a build (see main.tsx); goes away once both are chosen.
 */
const FONTS = {
  plex: ['"IBM Plex Sans"', '"IBM Plex Mono"'],
  geist: ['"Geist"', '"Geist Mono"'],
  google: ['"Google Sans Flex"', '"Google Sans Code"'],
} as const
type Font = keyof typeof FONTS

function stored<T extends string>(key: string, all: readonly T[]): T {
  const fromUrl = new URLSearchParams(location.search).get(key)
  const value = fromUrl ?? localStorage.getItem(`preview.${key}`)
  return all.find((v) => v === value) ?? all[0]
}

function applyFont(font: Font) {
  const [sans, mono] = FONTS[font]
  const { style } = document.documentElement
  style.setProperty("--app-font-sans", `${sans}, system-ui, sans-serif`)
  style.setProperty("--app-font-mono", `${mono}, ui-monospace, monospace`)
}

const initialFont = stored("font", Object.keys(FONTS) as Font[])
const initialLogo = stored("logo", LOGO_VARIANTS)
applyFont(initialFont)
setLogoVariant(initialLogo)

export function DesignPreview() {
  const [font, setFont] = useState<Font>(initialFont)
  const [logo, setLogo] = useState<LogoVariant>(initialLogo)
  const [open, setOpen] = useState(() => innerWidth >= 1024)
  if (!open) {
    return (
      <Button
        variant="outline"
        size="sm"
        className="fixed right-3 bottom-3 z-50 shadow-popover-sm"
        onClick={() => setOpen(true)}
      >
        Font / logo
      </Button>
    )
  }
  return (
    <div className="fixed right-3 bottom-3 z-50 flex flex-col items-end gap-1.5 rounded-xl border bg-popover p-1.5 shadow-popover-sm print:hidden">
      <SegmentedControl
        aria-label="Font"
        value={font}
        options={[
          { value: "plex", label: "Plex" },
          { value: "geist", label: "Geist" },
          { value: "google", label: "Google" },
        ]}
        onValueChange={(next) => {
          localStorage.setItem("preview.font", next)
          applyFont(next)
          setFont(next)
        }}
      />
      <SegmentedControl
        aria-label="Logo"
        value={logo}
        options={[
          { value: "ticks", label: "Logo 1" },
          { value: "scale", label: "Logo 2" },
          { value: "ruler", label: "Logo 3" },
        ]}
        onValueChange={(next) => {
          localStorage.setItem("preview.logo", next)
          setLogoVariant(next)
          setLogo(next)
        }}
      />
      <Button variant="ghost" size="xs" onClick={() => setOpen(false)}>
        Gizle
      </Button>
    </div>
  )
}
