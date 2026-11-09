import { MonitorIcon } from "lucide-react"
import { toast } from "sonner"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import {
  useAccountSessions,
  useRevokeOtherSessions,
  useRevokeSession,
} from "../hooks/use-account"
import { authMessages } from "../messages"

type Props = { open: boolean; onOpenChange: (open: boolean) => void }

/** Modal listing the account's signed-in devices with sign-out controls. */
export function SessionsDialog({ open, onOpenChange }: Props) {
  const t = useMessages(authMessages).sessions
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const { formatRelative } = useFormatters()
  const query = useAccountSessions(open)
  const revoke = useRevokeSession()
  const revokeOthers = useRevokeOtherSessions()
  const sessions = query.data ?? []
  const hasOthers = sessions.some((s) => !s.current)

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="gap-0 p-0 sm:max-w-lg">
        <DialogHeader className="gap-1.5 p-6 pb-4">
          <DialogTitle className="text-lg leading-[1.625rem] font-medium">
            {t.title}
          </DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <div className="px-6 pb-4">
          {query.isPending ? (
            <div className="flex justify-center py-6">
              <Spinner className="size-5 text-muted-foreground" />
            </div>
          ) : query.isError ? (
            <p className="text-sm text-error">{errorMessage(query.error)}</p>
          ) : sessions.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t.empty}</p>
          ) : (
            <ul className="m-0 flex list-none flex-col divide-y divide-gray-alpha-150 rounded-card-inner border border-gray-alpha-200 p-0">
              {sessions.map((session) => (
                <li
                  key={session.id}
                  className="flex items-center gap-3 px-4 py-3 text-sm"
                >
                  <MonitorIcon className="size-4 shrink-0 text-muted-foreground" />
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="flex items-center gap-2">
                      <span className="truncate font-medium">
                        {session.user_agent ?? t.unknownDevice}
                      </span>
                      {session.current ? (
                        <Badge variant="secondary">{t.current}</Badge>
                      ) : null}
                    </span>
                    <span className="truncate text-caption text-muted-foreground">
                      {[
                        session.ip,
                        session.last_seen_at
                          ? t.lastSeen(formatRelative(session.last_seen_at))
                          : t.started(formatRelative(session.created_at)),
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </div>
                  {session.current ? null : (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={revoke.isPending}
                      onClick={() =>
                        revoke.mutate(session.id, {
                          onSuccess: () => toast.success(t.revoked),
                          onError: (error) => toast.error(errorMessage(error)),
                        })
                      }
                    >
                      {t.revoke}
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
        <DialogFooter className="px-6 pb-6">
          <Button
            type="button"
            variant="outline"
            disabled={!hasOthers || revokeOthers.isPending}
            onClick={() =>
              revokeOthers.mutate(undefined, {
                onSuccess: ({ revoked }) =>
                  toast.success(t.revokedOthers(revoked)),
                onError: (error) => toast.error(errorMessage(error)),
              })
            }
          >
            {revokeOthers.isPending ? <Spinner /> : null}
            {t.revokeOthers}
          </Button>
          <Button type="button" onClick={() => onOpenChange(false)}>
            {common.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
