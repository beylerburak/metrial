/** Shown only when the server reports no installed PHP-FPM version (a development machine). */
export const FALLBACK_PHP_VERSIONS = ["8.4", "8.3", "8.2", "8.1"] as const
/** What the core gives a new plan on such a machine. */
export const FALLBACK_DEFAULT_PHP_VERSION = "8.3"
