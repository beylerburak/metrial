import { KeyRoundIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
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
import { Switch } from "@/components/ui/switch"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import {
  useAccountTokens,
  useRevokeToken,
  useSetTokenEnabled,
} from "../hooks/use-tokens"
import { tokensMessages } from "../messages"
import type { ApiToken, CreatedToken } from "../types"
import { AccountTokenCreatedDialog } from "./account-token-created-dialog"
import { ConnectionDetailsDialog } from "./connection-details"
import { CreateAccountTokenDialog } from "./create-account-token-dialog"

type Props = { open: boolean; onOpenChange: (open: boolean) => void }

/**
 * Account dialog for the signed-in admin's or staff member's own API tokens: the list with an
 * Enabled switch and a revoke button, and "Create token" (the token is shown once afterwards).
 */
export function AccountTokensDialog({ open, onOpenChange }: Props) {
  const t = useMessages(tokensMessages).account
  const rt = useMessages(tokensMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const { formatDate, formatRelative } = useFormatters()
  const query = useAccountTokens(open)
  const toggle = useSetTokenEnabled("own")
  const revoke = useRevokeToken("own")
  const [creating, setCreating] = useState(false)
  const [connecting, setConnecting] = useState(false)
  const [created, setCreated] = useState<CreatedToken | null>(null)
  const [revoking, setRevoking] = useState<ApiToken | null>(null)
  // Expiry is judged against the time the dialog was opened.
  const [now] = useState(() => Date.now())
  const tokens = query.data ?? []

  function details(token: ApiToken): string {
    const expired =
      token.expires_at !== null && Date.parse(token.expires_at) <= now
    return [
      t.created(formatDate(token.created_at)),
      token.last_used_at
        ? t.lastUsed(formatRelative(token.last_used_at))
        : t.neverUsed,
      token.expires_at
        ? expired
          ? t.expiredOn(formatDate(token.expires_at))
          : t.expires(formatDate(token.expires_at))
        : t.noExpiry,
    ].join(" · ")
  }

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent className="gap-0 p-0 sm:max-w-2xl">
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
            ) : tokens.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t.empty}</p>
            ) : (
              <ul className="m-0 flex max-h-80 list-none flex-col divide-y divide-gray-alpha-150 overflow-y-auto rounded-card-inner border border-gray-alpha-200 p-0">
                {tokens.map((token) => (
                  <li
                    key={token.id}
                    className="flex items-center gap-3 px-4 py-3 text-sm"
                  >
                    <KeyRoundIcon
                      className="size-4 shrink-0 text-muted-foreground"
                      strokeWidth={1.5}
                    />
                    <div className="flex min-w-0 flex-1 flex-col">
                      <span className="flex items-baseline gap-2">
                        <span className="truncate font-medium">
                          {token.name}
                        </span>
                        {token.hint ? (
                          <span className="text-xm text-subtle tabular-nums">
                            {`••••••${token.hint}`}
                          </span>
                        ) : null}
                      </span>
                      <span className="truncate text-xm text-secondary">
                        {details(token)}
                      </span>
                    </div>
                    <Switch
                      checked={token.enabled}
                      aria-label={rt.enabledFor(token.name)}
                      title={token.enabled ? rt.disable : rt.enable}
                      onCheckedChange={(enabled) =>
                        toggle.mutate({ name: token.name, enabled })
                      }
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      aria-label={t.revokeFor(token.name)}
                      title={rt.revoke}
                      onClick={() => {
                        revoke.reset()
                        setRevoking(token)
                      }}
                    >
                      <Trash2Icon strokeWidth={1.5} />
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <DialogFooter className="px-6 pb-6">
            <Button
              type="button"
              variant="outline"
              onClick={() => setConnecting(true)}
            >
              {rt.setup.connect}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => setCreating(true)}
            >
              <PlusIcon />
              {t.add}
            </Button>
            <Button type="button" onClick={() => onOpenChange(false)}>
              {common.close}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <ConnectionDetailsDialog open={connecting} onOpenChange={setConnecting} />
      <CreateAccountTokenDialog
        open={creating}
        onOpenChange={setCreating}
        onCreated={setCreated}
      />
      <AccountTokenCreatedDialog
        token={created}
        onClose={() => setCreated(null)}
      />
      <ConfirmDialog
        open={revoking !== null}
        onOpenChange={(next) => !next && setRevoking(null)}
        title={rt.revokeDialog.title(revoking?.name ?? "")}
        description={rt.revokeDialog.description}
        submitLabel={rt.revokeDialog.submit}
        destructive
        isPending={revoke.isPending}
        error={revoke.isError ? errorMessage(revoke.error) : null}
        onConfirm={() =>
          revoking &&
          revoke.mutate(revoking.name, { onSuccess: () => setRevoking(null) })
        }
      />
    </>
  )
}
