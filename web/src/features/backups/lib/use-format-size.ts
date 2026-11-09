import { INTL_LOCALES, useLocale } from "@/i18n"

/** Bytes as KB / MB / GB / TB in the current locale. */
export function useFormatSize() {
  const locale = useLocale()
  const number = new Intl.NumberFormat(INTL_LOCALES[locale], {
    maximumFractionDigits: 1,
  })
  return (bytes: number) => {
    if (bytes < 1024) return `${number.format(bytes)} B`
    const units = ["KB", "MB", "GB", "TB"]
    let value = bytes / 1024
    let unit = 0
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024
      unit += 1
    }
    return `${number.format(value)} ${units[unit]}`
  }
}
