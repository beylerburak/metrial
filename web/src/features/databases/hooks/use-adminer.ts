import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useLocale, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  adminerStatusQueryKey,
  fetchAdminerStatus,
  openInAdminer,
} from "../api"
import { databasesMessages } from "../messages"
import type { AdminerLink, Database, DatabaseEngine } from "../types"

/** The web UIs' state: admins and customers both read it. */
export function useAdminerStatus() {
  return useQuery({
    queryKey: adminerStatusQueryKey,
    queryFn: fetchAdminerStatus,
    staleTime: 60_000,
  })
}

/** True when the engine's web UI can open: set up and its files are there. */
export function useAdminerAvailable(engine: DatabaseEngine): boolean {
  const { data } = useAdminerStatus()
  if (!data) return false
  return engine === "mysql"
    ? data.configured && data.phpmyadmin_configured && data.phpmyadmin_installed
    : data.pgweb_configured && data.pgweb_installed
}

/**
 * Opens a database in its web UI in a new tab. The tab is opened on the click itself (popup
 * blockers only allow that) and pointed at the one-time link once the server has made it.
 */
export function useOpenInAdminer(database: Database) {
  const queryClient = useQueryClient()
  const t = useMessages(databasesMessages)
  const errorMessage = useErrorMessage()
  const locale = useLocale()
  const tool = database.engine === "mysql" ? "phpmyadmin" : "pgweb"
  const mutation = useMutation<AdminerLink, Error, Window | null>({
    mutationFn: () => openInAdminer(database.id, locale),
    onSuccess: (link, tab) => {
      // On a database UI host of its own the link starts there; else on the panel's origin.
      const target = link.origin ? `${link.origin}${link.path}` : link.path
      if (tab) {
        tab.opener = null
        tab.location.href = target
      } else {
        window.open(target, "_blank", "noopener")
      }
    },
    onError: (error, tab) => {
      tab?.close()
      toast.error(errorMessage(error, { 409: t.adminer.unavailable[tool] }))
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })

  return {
    isPending: mutation.isPending,
    open: () => {
      const tab = window.open("", "_blank")
      if (tab) tab.document.title = t.adminer.opening[tool](database.name)
      mutation.mutate(tab)
    },
  }
}
