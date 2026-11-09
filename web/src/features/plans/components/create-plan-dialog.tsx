import { PackageIcon } from "lucide-react"
import type { ReactNode } from "react"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { useMessages } from "@/i18n"

import { useCreatePlan } from "../hooks/use-create-plan"
import { toNewPlan } from "../lib/new-plan"
import { plansMessages } from "../messages"
import type { NewPlan } from "../types"
import { PlanFormFields } from "./plan-form-fields"

/** "Add plan" side peek; `defaults` prefills the form, `trigger` replaces the "+ Add plan" button. */
export function CreatePlanDialog({
  defaults,
  trigger,
}: {
  defaults?: Partial<NewPlan>
  trigger?: ReactNode
} = {}) {
  const mutation = useCreatePlan()
  const t = useMessages(plansMessages)
  const f = t.form

  return (
    <CreateSidePeek
      mutation={mutation}
      toPayload={toNewPlan}
      icon={PackageIcon}
      triggerLabel={t.add}
      title={f.title}
      submitLabel={f.submit}
      duplicateMessage={f.duplicate}
      trigger={trigger}
    >
      <PlanFormFields defaults={defaults} />
    </CreateSidePeek>
  )
}
