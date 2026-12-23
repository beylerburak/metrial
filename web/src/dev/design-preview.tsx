import { useState } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { Button } from "@/components/ui/button"

/**
 * Development only: switches the font on the running panel so candidates can be compared on real
 * pages. Never part of a build (see main.tsx); goes away once the font is chosen.
 *
 * San Francisco may not be shipped with a web app; it is the system font on Apple devices, and
 * other systems show their own.
 */
const FONTS = {
  plex: ['"IBM Plex Sans", system-ui', '"IBM Plex Mono", ui-monospace'],
  sf: [
    '-apple-system, BlinkMacSystemFont, "SF Pro Text", system-ui',
    'ui-monospace, "SF Mono", Menlo',
  ],
  inter: ['"Inter", system-ui', '"Geist Mono", ui-monospace'],
  geist: ['"Geist", system-ui', '"Geist Mono", ui-monospace'],
  google: ['"Google Sans Flex", system-ui', '"Google Sans Code", ui-monospace'],
} as const
type Font = keyof typeof FONTS

const IS_APPLE = /Mac|iPhone|iPad/.test(navigator.userAgent)

function storedFont(): Font {
  const value =
    new URLSearchParams(location.search).get("font") ??
    localStorage.getItem("preview.font")
  return (Object.keys(FONTS) as Font[]).find((f) => f === value) ?? "plex"
}

function applyFont(font: Font) {
  const [sans, mono] = FONTS[font]
  const { style } = document.documentElement
  style.setProperty("--app-font-sans", `${sans}, sans-serif`)
  style.setProperty("--app-font-mono", `${mono}, monospace`)
}

const initialFont = storedFont()
applyFont(initialFont)

export function DesignPreview() {
  const [font, setFont] = useState<Font>(initialFont)
  const [open, setOpen] = useState(() => innerWidth >= 1024)
  if (!open) {
    return (
      <Button
        variant="outline"
        size="sm"
        className="fixed right-3 bottom-3 z-50 shadow-popover-sm"
        onClick={() => setOpen(true)}
      >
        Font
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
          { value: "sf", label: "SF" },
          { value: "inter", label: "Inter" },
          { value: "geist", label: "Geist" },
          { value: "google", label: "Google" },
        ]}
        onValueChange={(next) => {
          localStorage.setItem("preview.font", next)
          applyFont(next)
          setFont(next)
        }}
      />
      {font === "sf" && !IS_APPLE ? (
        <p className="px-2 text-xs text-secondary">
          SF yalnız Apple cihazda görünür
        </p>
      ) : null}
      <Button variant="ghost" size="xs" onClick={() => setOpen(false)}>
        Gizle
      </Button>
    </div>
  )
}
