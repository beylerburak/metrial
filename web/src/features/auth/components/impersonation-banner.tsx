import { EyeIcon } from "lucide-react"
import { useNavigate } from "react-router"

import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useStopImpersonation } from "../hooks/use-impersonation"
import { useSession } from "../hooks/use-session"
import { authMessages } from "../messages"

/** Persistent bar while an admin is looking at the panel as a customer. */
export function ImpersonationBanner() {
  const impersonating = useSession().data?.impersonating
  const t = useMessages(authMessages).impersonation
  const localize = useLocalizedPath()
  const navigate = useNavigate()
  const stop = useStopImpersonation()

  if (!impersonating) return null

  return (
    <div
      role="status"
      className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1 border-b border-status-warning/40 bg-status-warning/15 px-3 py-1.5 text-sm"
    >
      <span className="flex items-center gap-2 font-medium">
        <EyeIcon className="size-4" aria-hidden />
        {t.viewingAs(impersonating.customer_name)}
      </span>
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={stop.isPending}
        onClick={() =>
          stop.mutate(undefined, {
            onSuccess: () =>
              void navigate(
                localize(`/customers/${impersonating.customer_id}`)
              ),
          })
        }
      >
        {stop.isPending ? <Spinner /> : null}
        {t.back}
      </Button>
    </div>
  )
}
