import { lazy, Suspense, useState } from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { PlusIcon, XIcon } from "lucide-react"
import { toast } from "sonner"

import { CopyButton } from "@/components/shared/copy-button"
import { FormDialog } from "@/components/shared/form-dialog"
import { QueryError } from "@/components/shared/query-error"
import {
  CommandChip,
  PaneBar,
  PaneBody,
  PaneEmpty,
  PaneFooter,
  PaneGroup,
  PaneRow,
  ToolPanes,
} from "@/components/shared/tool-panes"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { Textarea } from "@/components/ui/textarea"
import { actionsQueryKey } from "@/features/activity"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"

import { accessKey, changeAccess, fetchAccess } from "../api"
import { accessMessages } from "../messages"
import type { AccessChange } from "../types"

const Terminal = lazy(() => import("./terminal"))

/**
 * Terminal tab, a two-pane tool: the left pane holds the connection (user, host,
 * port, host key), the SSH keys and the password login; its footer connects the web terminal.
 * The right pane is the terminal itself.
 */
export function AccessSection({ id }: { id: number }) {
  const t = useMessages(accessMessages)
  const isOperator = useIsOperator()
  const query = useQuery({
    queryKey: accessKey(id),
    queryFn: () => fetchAccess(id),
  })
  const client = useQueryClient()
  const [dialog, setDialog] = useState<"key" | "password" | null>(null)
  const [key, setKey] = useState("")
  const [password, setPassword] = useState("")
  const [connected, setConnected] = useState(false)
  const mutation = useMutation({
    mutationFn: (body: AccessChange) => changeAccess(id, body),
    onSuccess: () => {
      setKey("")
      setPassword("")
      setDialog(null)
      toast.success(t.save)
      void client.invalidateQueries({ queryKey: accessKey(id) })
      void client.invalidateQueries({ queryKey: actionsQueryKey })
    },
    onError: (e) => toast.error(e.message),
  })

  if (query.error) return <QueryError error={query.error} />
  const info = query.data
  if (!info) return <Skeleton className="h-[480px] w-full rounded-xl" />

  // Customers manage keys and the password only while their plan allows shell access.
  const manage = isOperator || info.shell_access !== "none"
  const canConnect = info.active && info.shell_access === "ssh"
  const command = `ssh ${info.port === 22 ? "" : `-p ${info.port} `}${info.user}@${info.host}`

  const left = (
    <>
      <PaneBar
        title={
          <>
            <Badge
              variant="secondary"
              size="sm"
              className="rounded-md px-1.5 uppercase"
            >
              {info.shell_access === "ssh" ? "ssh" : "sftp"}
            </Badge>
            <span className="truncate text-sm font-normal">
              {info.user}@{info.host}:{info.port}
            </span>
          </>
        }
      />
      <PaneBody className="px-3 py-2">
        <PaneRow label={t.shell}>
          <span className="text-secondary">{t.shells[info.shell_access]}</span>
        </PaneRow>
        <PaneRow label={t.user}>
          <span className="text-gray-alpha-700 tabular-nums">{info.user}</span>
        </PaneRow>
        <PaneRow label={t.host}>
          <span className="truncate text-gray-alpha-700 tabular-nums">
            {info.host}
          </span>
        </PaneRow>
        <PaneRow label={t.port}>
          <span className="text-gray-alpha-700 tabular-nums">{info.port}</span>
        </PaneRow>
        <PaneRow label={t.fingerprint} muted={!info.fingerprint}>
          {info.fingerprint ? (
            <>
              <span
                className="max-w-48 truncate font-mono text-xm text-gray-alpha-700"
                title={info.fingerprint}
              >
                {info.fingerprint}
              </span>
              <CopyButton
                value={info.fingerprint}
                label={t.copy}
                copiedLabel={t.copied}
                size="icon-3xs"
              />
            </>
          ) : (
            <span className="text-xm text-subtle">{t.unknown}</span>
          )}
        </PaneRow>
        {manage ? (
          <PaneGroup title={t.keys}>
            {info.keys.length === 0 ? (
              <PaneRow label={t.noKeys} muted />
            ) : (
              info.keys.map((k) => (
                <div key={k.id} className="hstack min-h-8 items-center gap-2">
                  <span
                    className="min-w-0 flex-1 truncate font-mono text-xm text-gray-alpha-700"
                    title={k.public_key}
                  >
                    {k.public_key}
                  </span>
                  <Button
                    variant="ghost"
                    size="icon-2xs"
                    aria-label={t.removeKey}
                    title={t.removeKey}
                    disabled={mutation.isPending}
                    onClick={() =>
                      mutation.mutate({ operation: "remove_key", key_id: k.id })
                    }
                    className="text-secondary hover:text-foreground"
                  >
                    <XIcon />
                  </Button>
                </div>
              ))
            )}
            <Button
              variant="outline"
              size="sm"
              className="mt-2 self-start"
              onClick={() => setDialog("key")}
            >
              <PlusIcon />
              {t.add}
            </Button>
          </PaneGroup>
        ) : null}
        {manage ? (
          <PaneGroup title={t.passwordTitle}>
            <p className="pb-2 text-sm text-secondary">{t.passwordHint}</p>
            <div className="hstack flex-wrap gap-2 pb-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => setDialog("password")}
              >
                {t.set}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                disabled={mutation.isPending}
                onClick={() =>
                  mutation.mutate({ operation: "password", password: null })
                }
              >
                {t.disable}
              </Button>
            </div>
          </PaneGroup>
        ) : null}
      </PaneBody>
      <PaneFooter>
        <Button
          size="sm"
          variant={connected ? "outline" : "default"}
          disabled={!canConnect}
          onClick={() => setConnected(!connected)}
        >
          {connected ? t.disconnect : t.connect}
        </Button>
      </PaneFooter>
    </>
  )

  return (
    <>
      <ToolPanes left={left}>
        <PaneBar title={t.webTerminal}>
          {isOperator && canConnect ? (
            <CommandChip
              className="w-72 max-md:hidden"
              action={
                <CopyButton
                  value={command}
                  label={t.copy}
                  copiedLabel={t.copied}
                  size="icon-3xs"
                />
              }
            >
              {command}
            </CommandChip>
          ) : null}
        </PaneBar>
        {connected && canConnect ? (
          <Suspense>
            <Terminal id={id} />
          </Suspense>
        ) : (
          <PaneEmpty>
            {canConnect ? t.terminalEmpty : t.terminalUnavailable}
          </PaneEmpty>
        )}
      </ToolPanes>

      <FormDialog
        open={dialog === "key"}
        onOpenChange={(open) => setDialog(open ? "key" : null)}
        title={t.addKeyTitle}
        description={t.addKeyDescription}
        submitLabel={t.add}
        disabled={!key.trim()}
        isPending={mutation.isPending}
        onSubmit={() =>
          mutation.mutate({ operation: "add_key", public_key: key.trim() })
        }
      >
        <Textarea
          aria-label={t.key}
          placeholder="ssh-ed25519 AAAA… user@laptop"
          value={key}
          onChange={(e) => setKey(e.target.value)}
          className="min-h-24 font-mono text-xm"
          required
        />
      </FormDialog>

      <FormDialog
        open={dialog === "password"}
        onOpenChange={(open) => setDialog(open ? "password" : null)}
        title={t.passwordDialog}
        description={t.passwordDialogDescription}
        submitLabel={t.set}
        disabled={password.length < 12}
        isPending={mutation.isPending}
        onSubmit={() => mutation.mutate({ operation: "password", password })}
      >
        <Input
          type="password"
          aria-label={t.password}
          placeholder={t.password}
          autoComplete="new-password"
          minLength={12}
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          required
        />
      </FormDialog>
    </>
  )
}
