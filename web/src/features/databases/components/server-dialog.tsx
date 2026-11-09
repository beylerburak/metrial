import { useQueryClient } from "@tanstack/react-query"
import { TriangleAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { FormDialog } from "@/components/shared/form-dialog"
import { Button } from "@/components/ui/button"
import {
  Field,
  FieldDescription,
  FieldGroup,
  FieldLabel,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { databaseServersQueryKey } from "../api"
import {
  useDatabaseServerCheck,
  useSaveDatabaseServer,
} from "../hooks/use-database-servers"
import { databaseNames } from "../lib/database-names"
import { databasesMessages } from "../messages"
import type { DatabaseEngine, DatabaseServer } from "../types"

const DEFAULT_PORT: Record<DatabaseEngine, number> = {
  mysql: 3306,
  postgres: 5432,
}

/**
 * Connection settings of one engine in a dialog. Saved values fill the fields; values from the
 * server environment are only placeholders ("From the server environment") and can be
 * overridden. Mount it only while open so it starts from the current saved values.
 *
 * Another host/port while the engine has customer databases leaves them on the current server:
 * the dialog lists them (from the server's read-only check) and unlocks Save only after the
 * current host is typed, then saves with `force`.
 */
export function ServerDialog({
  server,
  onClose,
}: {
  server: DatabaseServer
  onClose: () => void
}) {
  const t = useMessages(databasesMessages)
  const s = t.servers
  const name = t.engines[server.engine]
  const errorMessage = useErrorMessage()
  const save = useSaveDatabaseServer()
  const saved = server.source === "settings"
  const fromEnvironment = server.source === "environment"
  const [host, setHost] = useState(saved ? (server.host ?? "") : "")
  const [port, setPort] = useState(saved ? String(server.port ?? "") : "")
  const [user, setUser] = useState(saved ? (server.admin_user ?? "") : "")
  const [password, setPassword] = useState("")
  const [changing, setChanging] = useState(false)
  const [typed, setTyped] = useState("")
  const queryClient = useQueryClient()
  const id = `database-server-${server.engine}`
  const portNumber =
    port.trim() === "" ? DEFAULT_PORT[server.engine] : Number(port)
  const showPassword = !saved || changing
  const portValid =
    Number.isInteger(portNumber) && portNumber > 0 && portNumber <= 65535
  const ready =
    host.trim() !== "" &&
    user.trim() !== "" &&
    portValid &&
    (saved || password !== "")

  // Only an engine with databases and a current server can leave something behind.
  const currentHost = server.host
  const mayLeave =
    server.databases > 0 &&
    currentHost !== null &&
    host.trim() !== "" &&
    portValid
  const check = useDatabaseServerCheck(
    server.engine,
    host.trim(),
    portNumber,
    mayLeave
  )
  const checking =
    mayLeave && !check.isError && (!check.settled || check.isPending)
  const leaving =
    mayLeave && check.settled && check.data?.needs_force === true
      ? check.data
      : null
  const confirmed = leaving === null || typed.trim() === currentHost

  const inUse =
    save.error instanceof ApiError &&
    save.error.code === "database_server_in_use"

  function submit() {
    if (!ready || checking || !confirmed) return
    save.mutate(
      {
        engine: server.engine,
        input: {
          host: host.trim(),
          port: portNumber,
          admin_user: user.trim(),
          ...(password !== "" ? { password } : {}),
          ...(leaving ? { force: true } : {}),
        },
      },
      {
        onSuccess: onClose,
        onError: (error) => {
          // Someone added a database meanwhile: fetch the list again so the warning shows.
          if (
            error instanceof ApiError &&
            error.code === "database_server_in_use"
          ) {
            void queryClient.invalidateQueries({
              queryKey: databaseServersQueryKey,
            })
          }
        },
      }
    )
  }

  const placeholder = (value: string | number | null, fallback: string) =>
    fromEnvironment && value !== null ? String(value) : fallback

  return (
    <FormDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={s.configureTitle(name)}
      description={fromEnvironment ? s.fromEnvironment : s.saveHint}
      submitLabel={s.save}
      disabled={!ready || checking || !confirmed}
      isPending={save.isPending}
      error={
        save.isError
          ? inUse && !leaving
            ? s.change.inUse
            : errorMessage(save.error)
          : null
      }
      onSubmit={submit}
    >
      <FieldGroup>
        <div className="grid gap-4 sm:grid-cols-[1fr_7rem]">
          <Field>
            <FieldLabel htmlFor={`${id}-host`}>{s.host}</FieldLabel>
            <Input
              id={`${id}-host`}
              value={host}
              placeholder={placeholder(server.host, "127.0.0.1")}
              autoComplete="off"
              maxLength={253}
              onChange={(event) => setHost(event.target.value)}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor={`${id}-port`}>{s.port}</FieldLabel>
            <Input
              id={`${id}-port`}
              inputMode="numeric"
              value={port}
              placeholder={placeholder(
                server.port,
                String(DEFAULT_PORT[server.engine])
              )}
              autoComplete="off"
              maxLength={5}
              onChange={(event) =>
                setPort(event.target.value.replace(/\D/g, ""))
              }
            />
          </Field>
        </div>
        <Field>
          <FieldLabel htmlFor={`${id}-user`}>{s.adminUser}</FieldLabel>
          <Input
            id={`${id}-user`}
            value={user}
            placeholder={placeholder(
              server.admin_user,
              server.engine === "mysql" ? "root" : "postgres"
            )}
            autoComplete="off"
            maxLength={64}
            onChange={(event) => setUser(event.target.value)}
          />
          <FieldDescription>{s.adminUserHint}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel htmlFor={`${id}-password`}>{s.password}</FieldLabel>
          {showPassword ? (
            <>
              <Input
                id={`${id}-password`}
                type="password"
                value={password}
                autoComplete="new-password"
                onChange={(event) => setPassword(event.target.value)}
              />
              {saved ? (
                <FieldDescription>{s.passwordKeep}</FieldDescription>
              ) : null}
            </>
          ) : (
            <div className="flex h-9 items-center justify-between gap-3 text-sm">
              <span className="text-secondary">{s.passwordSet}</span>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setChanging(true)}
              >
                {s.passwordChange}
              </Button>
            </div>
          )}
        </Field>
        {leaving && currentHost ? (
          <>
            <Callout
              variant="caution"
              icon={TriangleAlertIcon}
              lead={s.change.lead(
                leaving.databases.length,
                leaving.current ?? currentHost
              )}
            >
              {s.change.description}{" "}
              <span className="font-mono">
                {databaseNames(leaving.databases, s.change.more)}
              </span>
            </Callout>
            <Field>
              <FieldLabel htmlFor={`${id}-confirm`}>
                {s.change.confirm(currentHost)}
              </FieldLabel>
              <Input
                id={`${id}-confirm`}
                value={typed}
                placeholder={currentHost}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                onChange={(event) => setTyped(event.target.value)}
              />
            </Field>
          </>
        ) : null}
      </FieldGroup>
    </FormDialog>
  )
}
