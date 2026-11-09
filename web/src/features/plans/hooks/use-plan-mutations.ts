import { useMessages } from "@/i18n"
import { useRecordMutation } from "@/lib/use-record-mutation"

import { deletePlan, updatePlan } from "../api"
import { plansMessages } from "../messages"
import type { Plan } from "../types"

/** Every cached query: a plan's name and PHP version show on subscriptions and the log too. */
const EVERYTHING = [[]]

export function useUpdatePlan() {
  const t = useMessages(plansMessages)

  return useRecordMutation({
    mutationFn: updatePlan,
    invalidate: EVERYTHING,
    successMessage: (plan) => t.updated(plan.name),
  })
}

export function useDeletePlan() {
  const t = useMessages(plansMessages)

  return useRecordMutation({
    mutationFn: (plan: Plan) => deletePlan(plan.id),
    invalidate: EVERYTHING,
    successMessage: (_, plan) => t.deleted(plan.name),
  })
}
