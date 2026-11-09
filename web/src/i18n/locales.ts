export const LOCALES = ["en", "tr"] as const
export type Locale = (typeof LOCALES)[number]

export const DEFAULT_LOCALE: Locale = "en"

export const LOCALE_LABELS: Record<Locale, string> = {
  en: "English",
  tr: "Türkçe",
}

export const INTL_LOCALES: Record<Locale, string> = {
  en: "en-US",
  tr: "tr-TR",
}

/** URL prefix for a locale: the default locale lives at the root, others under `/<locale>`. */
export function localePrefix(locale: Locale): string {
  return locale === DEFAULT_LOCALE ? "" : `/${locale}`
}

/** Removes a leading locale segment: `/tr/plans` -> `/plans`, `/tr` -> `/`. */
export function stripLocale(pathname: string): string {
  for (const locale of LOCALES) {
    const prefix = localePrefix(locale)
    if (prefix && (pathname === prefix || pathname.startsWith(`${prefix}/`))) {
      return pathname.slice(prefix.length) || "/"
    }
  }
  return pathname
}

/** Builds the URL of an app path (`/plans`) in the given locale. */
export function localizePath(path: string, locale: Locale): string {
  const prefix = localePrefix(locale)
  if (!prefix) {
    return path
  }
  return path === "/" ? prefix : `${prefix}${path}`
}
