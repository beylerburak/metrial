import {
  useMutation,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query"
import { toast } from "sonner"

type UseRecordMutationOptions<TData, TVariables> = {
  mutationFn: (variables: TVariables) => Promise<TData>
  /** Queries refreshed after success (lists, detail, the action log). */
  invalidate: QueryKey[]
  /** Localized success toast. */
  successMessage: (result: TData, variables: TVariables) => string
  onSuccess?: (result: TData, variables: TVariables) => void
}

/** Update/delete mutation: refreshes the given queries and shows a success toast. */
export function useRecordMutation<TData, TVariables>({
  mutationFn,
  invalidate,
  successMessage,
  onSuccess,
}: UseRecordMutationOptions<TData, TVariables>) {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn,
    onSuccess: (result, variables) => {
      for (const queryKey of invalidate) {
        void queryClient.invalidateQueries({ queryKey })
      }
      toast.success(successMessage(result, variables))
      onSuccess?.(result, variables)
    },
  })
}
