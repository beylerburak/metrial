import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"

import { gitQueryKeys, saveBuildSettings } from "../api"
import { gitDeployMessages } from "../messages"
import type { BuildSettingsInput } from "../types"

/** Replaces the build command, publish directory and variables of the site. */
export function useSaveBuildSettings(domainId: number) {
  const queryClient = useQueryClient()
  const t = useMessages(gitDeployMessages)

  return useMutation({
    mutationFn: (settings: BuildSettingsInput) =>
      saveBuildSettings(domainId, settings),
    onSuccess: () => {
      for (const queryKey of [...gitQueryKeys, actionsQueryKey]) {
        void queryClient.invalidateQueries({ queryKey })
      }
      toast.success(t.build.saved)
    },
  })
}
