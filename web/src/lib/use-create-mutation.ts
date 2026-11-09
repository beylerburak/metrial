import {
  useMutation,
  useQueryClient,
  type QueryKey,
} from "@tanstack/react-query"
import { toast } from "sonner"

type UseCreateMutationOptions<TData, TVariables> = {
  mutationFn: (variables: TVariables) => Promise<TData>
  /** Query invalidated after a successful create (the list the new record joins). */
  queryKey: QueryKey
  /** Further queries to refresh, e.g. the action log. */
  alsoInvalidate?: QueryKey[]
  /** Localized success toast text for the created record. */
  successMessage: (created: TData) => string
}

/** Create mutation that refreshes its list query and shows a success toast. */
export function useCreateMutation<TData, TVariables>({
  mutationFn,
  queryKey,
  alsoInvalidate = [],
  successMessage,
}: UseCreateMutationOptions<TData, TVariables>) {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn,
    onSuccess: (created) => {
      for (const key of [queryKey, ...alsoInvalidate]) {
        void queryClient.invalidateQueries({ queryKey: key })
      }
      toast.success(successMessage(created))
    },
  })
}
