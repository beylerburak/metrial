import { useMemo } from "react"

import { INTL_LOCALES, useLocale } from "@/i18n"

const UNITS = ["B", "KB", "MB", "GB", "TB"]

/** `16384` -> "16 KB", locale-aware. */
export function useFormatBytes() {
  const locale = useLocale()
  return useMemo(() => {
    const numbers = new Intl.NumberFormat(INTL_LOCALES[locale], {
      maximumFractionDigits: 1,
    })
    return (bytes: number) => {
      let value = bytes
      let unit = 0
      while (value >= 1024 && unit < UNITS.length - 1) {
        value /= 1024
        unit += 1
      }
      return `${numbers.format(value)} ${UNITS[unit]}`
    }
  }, [locale])
}

/** Targets typed one per line or comma separated. */
export function splitTargets(text: string): string[] {
  return text
    .split(/[\s,;]+/)
    .map((t) => t.trim())
    .filter(Boolean)
}
