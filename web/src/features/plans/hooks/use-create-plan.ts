import { useMessages } from "@/i18n"
import { useCreateMutation } from "@/lib/use-create-mutation"

import { createPlan, plansQueryKey } from "../api"
import { plansMessages } from "../messages"

export function useCreatePlan() {
  const t = useMessages(plansMessages)

  return useCreateMutation({
    mutationFn: createPlan,
    queryKey: plansQueryKey,
    successMessage: (plan) => t.created(plan.name),
  })
}
