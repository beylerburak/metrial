import { useMemo } from "react"

import { INTL_LOCALES, commonMessages, useLocale } from "@/i18n"

import { isUnlimited } from "./limits"

/** Locale-aware formatters for dates, relative times and storage sizes. */
export function useFormatters() {
  const locale = useLocale()

  return useMemo(() => {
    const dates = new Intl.DateTimeFormat(INTL_LOCALES[locale], {
      dateStyle: "medium",
    })
    const dateTimes = new Intl.DateTimeFormat(INTL_LOCALES[locale], {
      dateStyle: "medium",
      timeStyle: "medium",
    })
    const relative = new Intl.RelativeTimeFormat(INTL_LOCALES[locale], {
      numeric: "auto",
    })
    const numbers = new Intl.NumberFormat(INTL_LOCALES[locale], {
      maximumFractionDigits: 1,
    })
    const unlimited = commonMessages[locale].unlimited
    const formatMegabytes = (mb: number) =>
      mb >= 1024
        ? `${numbers.format(mb / 1024)} GB`
        : `${numbers.format(mb)} MB`

    return {
      formatDate: (iso: string) => dates.format(new Date(iso)),
      /** A calendar day (`YYYY-MM-DD`) as stored, without shifting it by the time zone. */
      formatDay: (day: string) => {
        const [y, m, d] = day.split("-").map(Number)
        return dates.format(new Date(y, m - 1, d))
      },
      formatDateTime: (iso: string) => dateTimes.format(new Date(iso)),
      /** "5 minutes ago", "yesterday"; falls back to the date after a month. */
      formatRelative: (iso: string) => {
        const seconds = (Date.parse(iso) - Date.now()) / 1000
        const steps: [Intl.RelativeTimeFormatUnit, number][] = [
          ["second", 60],
          ["minute", 60],
          ["hour", 24],
          ["day", 30],
        ]
        let value = seconds
        for (const [unit, size] of steps) {
          if (Math.abs(value) < size) {
            return relative.format(Math.round(value), unit)
          }
          value /= size
        }
        return dates.format(new Date(iso))
      },
      formatMegabytes,
      /** At most one decimal. */
      formatNumber: (n: number) => numbers.format(n),
      /** A plan count limit; 0 = "Unlimited". */
      formatLimit: (n: number) =>
        isUnlimited(n) ? unlimited : numbers.format(n),
      /** A plan size limit in MB; 0 = "Unlimited". */
      formatLimitMegabytes: (mb: number) =>
        isUnlimited(mb) ? unlimited : formatMegabytes(mb),
    }
  }, [locale])
}
