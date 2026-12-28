import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { useErrorMessage } from "@/lib/use-error-message"

import { subscriptionQueryKey, updateFeatures } from "../api"
import type { FeatureKey } from "../types"

/** Replaces the features a project shows; the tab row itself is the confirmation. */
export function useUpdateFeatures(id: number) {
  const queryClient = useQueryClient()
  const errorMessage = useErrorMessage()

  return useMutation({
    mutationFn: (features: FeatureKey[]) => updateFeatures(id, features),
    onSuccess: (project) => {
      queryClient.setQueryData(subscriptionQueryKey(id), project)
      void queryClient.invalidateQueries()
    },
    onError: (error) => toast.error(errorMessage(error)),
  })
}
