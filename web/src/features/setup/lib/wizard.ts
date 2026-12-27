import type { SetupStatus, StepKey } from "../types"

/** A step of the wizard, or the closing summary. */
export type WizardKey = StepKey | "summary"

/** Steps that are about customers: the own view leaves them out. */
const CUSTOMER_STEPS: readonly StepKey[] = ["defaults", "customer"]

export function forOwnView(status: SetupStatus): SetupStatus {
  return {
    ...status,
    steps: status.steps.filter((s) => !CUSTOMER_STEPS.includes(s.key)),
  }
}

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
