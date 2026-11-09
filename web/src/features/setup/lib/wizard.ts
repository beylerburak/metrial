import type { SetupStatus, StepKey } from "../types"

/** A step of the wizard, or the closing summary. */
export type WizardKey = StepKey | "summary"

/** URL search parameter holding the open step (resumable, linkable). */
export const STEP_PARAM = "step"

export function wizardKeys(status: SetupStatus): WizardKey[] {
  return [...status.steps.map((s) => s.key), "summary"]
}

/** Where the wizard opens: the first required step still to do, else the summary. */
export function firstOpenStep(status: SetupStatus): WizardKey {
  return (
    status.steps.find((s) => s.status === "todo" && !s.optional)?.key ??
    "summary"
  )
}

export function isWizardKey(
  status: SetupStatus,
  value: string | null
): value is WizardKey {
  return value !== null && wizardKeys(status).includes(value as WizardKey)
}
