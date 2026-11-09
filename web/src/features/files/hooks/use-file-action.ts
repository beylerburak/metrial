import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { hasCodeMessage, useErrorMessage } from "@/lib/use-error-message"

import { filesQueryKey } from "../api"
import { filesMessages } from "../messages"

/**
 * A file manager write: refreshes listings, usage and the activity log, shows a success
 * toast, and an error toast unless the caller shows the error itself.
 */
export function useFileAction<TVariables, TData>(
  subscriptionId: number,
  mutationFn: (variables: TVariables) => Promise<TData>,
  success: (data: TData, variables: TVariables) => string,
  { toastErrors = true }: { toastErrors?: boolean } = {}
) {
  const queryClient = useQueryClient()
  const errorMessage = useFileErrorMessage()

  return useMutation({
    mutationFn,
    onSuccess: (data, variables) => toast.success(success(data, variables)),
    onError: (error) => {
      if (toastErrors) {
        toast.error(errorMessage(error))
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({
        queryKey: filesQueryKey(subscriptionId),
        // An open editor owns its text; reloading it would drop typing done meanwhile.
        predicate: (query) => query.queryKey[2] !== "text",
      })
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })
}

/**
 * API errors with the file manager's own wording for 404 and 409. A 400 keeps the server's
 * reason (invalid path, limit exceeded, unsupported archive), which says what to fix.
 */
export function useFileErrorMessage() {
  const errorMessage = useErrorMessage()
  const t = useMessages(filesMessages)
  return (error: unknown) => {
    if (hasCodeMessage(error)) {
      return errorMessage(error)
    }
    if (error instanceof ApiError && error.status === 400) {
      return error.message
    }
    if (error instanceof ApiError && error.message.includes("disk space")) {
      return t.errors.quota
    }
    return errorMessage(error, { 404: t.errors[404], 409: t.errors[409] })
  }
}
