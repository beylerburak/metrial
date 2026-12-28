import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import {
  fetchSubscriptionEnv,
  saveSubscriptionEnv,
  subscriptionEnvQueryKey,
} from "../api"
import { gitDeployMessages } from "../messages"
import type { EnvInput } from "../types"

export const subscriptionEnvQuery = (subscriptionId: number) =>
  queryOptions({
    queryKey: subscriptionEnvQueryKey(subscriptionId),
    queryFn: () => fetchSubscriptionEnv(subscriptionId),
  })

export function useSubscriptionEnv(subscriptionId: number) {
  return useQuery(subscriptionEnvQuery(subscriptionId))
}

/** Replaces the shared variables; node apps that use them are restarted by the server. */
export function useSaveSubscriptionEnv(subscriptionId: number) {
  const queryClient = useQueryClient()
  const { sharedEnv: t } = useMessages(gitDeployMessages)

  return useMutation({
    mutationFn: (env: EnvInput[]) => saveSubscriptionEnv(subscriptionId, env),
    onSuccess: ({ env, restarted }) => {
      queryClient.setQueryData(subscriptionEnvQueryKey(subscriptionId), {
        env,
      })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
      toast.success(
        restarted.length > 0 ? t.savedRestarted(restarted) : t.saved
      )
    },
  })
}
