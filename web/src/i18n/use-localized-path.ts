import { useCallback } from "react"

import { useLocale } from "./locale-context"
import { localizePath } from "./locales"

/** Returns a function that maps app paths (`/plans`) to URLs in the current locale. */
export function useLocalizedPath() {
  const locale = useLocale()
  return useCallback((path: string) => localizePath(path, locale), [locale])
}
