import { useMutation, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { openMailboxWebmail } from "../api"
import { mailMessages } from "../messages"
import type { WebmailAddress, WebmailLink } from "../types"

type Target = {
  mailbox: { id: number; address: string }
  /** The domain's webmail login page: opened instead when single sign-on is not possible. */
  fallback: WebmailAddress | null
  tab: Window | null
}

/**
 * Opens Roundcube already logged in as a mailbox (single-use link from the panel). The tab is
 * opened on the click itself (popup blockers only allow that) and pointed at the link once the
 * server has made it. When the server refuses (409: no single sign-on here, suspended, ...) the
 * login page opens instead with the reason in a toast.
 */
export function useOpenWebmail() {
  const queryClient = useQueryClient()
  const t = useMessages(mailMessages).domains.webmail
  const errorMessage = useErrorMessage()
  const mutation = useMutation<WebmailLink, Error, Target>({
    mutationFn: ({ mailbox }) => openMailboxWebmail(mailbox.id),
    onSuccess: (link, { tab }) => {
      if (tab) {
        tab.opener = null
        tab.location.href = link.url
      } else {
        window.open(link.url, "_blank", "noopener")
      }
    },
    onError: (error, { tab, fallback }) => {
      if (fallback && error instanceof ApiError && error.status === 409) {
        if (tab) {
          tab.opener = null
          tab.location.href = fallback.url
        } else {
          window.open(fallback.url, "_blank", "noopener,noreferrer")
        }
        toast.info(t.fallback(errorMessage(error)))
        return
      }
      tab?.close()
      toast.error(errorMessage(error))
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
    },
  })

  return {
    isPending: mutation.isPending,
    open: (
      mailbox: { id: number; address: string },
      fallback: WebmailAddress | null
    ) => {
      const tab = window.open("", "_blank")
      if (tab) tab.document.title = t.opening(mailbox.address)
      mutation.mutate({ mailbox, fallback, tab })
    },
  }
}
