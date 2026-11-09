import { FALLBACK_DEFAULT_PHP_VERSION, FALLBACK_PHP_VERSIONS } from "../config"
import type { PhpVersions } from "../types"

export type PhpOption = { version: string; notInstalled: boolean }

export type PhpChoices = {
  options: PhpOption[]
  /** The pre-selected version: the plan's own when editing, otherwise the newest. */
  selected: string
  /** False when the server reported nothing and the known list stands in. */
  detected: boolean
}

/**
 * Versions the plan form offers: the server's installed ones, newest first. An existing plan
 * keeps its version in the list, marked when the server does not have it. With nothing
 * detected the known list stands in and nothing can be marked.
 */
export function phpChoices(
  server: PhpVersions | undefined,
  planVersion?: string
): PhpChoices {
  const installed = server?.installed ?? []
  const detected = installed.length > 0
  const known: readonly string[] = detected ? installed : FALLBACK_PHP_VERSIONS
  const options: PhpOption[] = known.map((version) => ({
    version,
    notInstalled: false,
  }))
  if (planVersion && !known.includes(planVersion)) {
    options.unshift({ version: planVersion, notInstalled: detected })
  }
  return {
    options,
    selected:
      planVersion ??
      (detected ? server?.default : null) ??
      (detected ? options[0].version : FALLBACK_DEFAULT_PHP_VERSION),
    detected,
  }
}
