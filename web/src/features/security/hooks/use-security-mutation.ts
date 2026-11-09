import { useMutation, useQueryClient } from "@tanstack/react-query"
import { actionsQueryKey } from "@/features/activity"
export function useSecurityMutation<T>(fn: (value: T) => Promise<unknown>) {
  const client = useQueryClient()
  return useMutation({
    mutationFn: fn,
    onSuccess: async () => {
      await Promise.all([
        client.invalidateQueries({ queryKey: ["security"] }),
        client.invalidateQueries({ queryKey: actionsQueryKey }),
      ])
    },
  })
}
