import { CircleAlertIcon } from "lucide-react"
import { useState, type FormEvent } from "react"

import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionHeader } from "@/components/shared/section-card"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useSaveSubscriptionEnv,
  useSubscriptionEnv,
} from "../hooks/use-subscription-env"
import { rowsFrom, toEnvInput, type VariableRow } from "../lib/build"
import { gitDeployMessages } from "../messages"
import type { SubscriptionEnv } from "../types"
import { BuildVariablesEditor } from "./build-variables-editor"

/** Variables every site of the subscription gets; a site's own variable wins. */
export function SharedEnvCard({ subscriptionId }: { subscriptionId: number }) {
  const { sharedEnv: t } = useMessages(gitDeployMessages)
  const query = useSubscriptionEnv(subscriptionId)

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={t.title} description={t.description} />
      <QueryBoundary query={query} skeleton="section">
        {(env) => <EnvForm subscriptionId={subscriptionId} env={env} />}
      </QueryBoundary>
    </section>
  )
}

function EnvForm({
  subscriptionId,
  env,
}: {
  subscriptionId: number
  env: SubscriptionEnv
}) {
  const { sharedEnv: t } = useMessages(gitDeployMessages)
  const errorMessage = useErrorMessage()
  const save = useSaveSubscriptionEnv(subscriptionId)
  const [rows, setRows] = useState<VariableRow[]>(() => rowsFrom(env))

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    save.mutate(toEnvInput(rows), {
      // Secrets come back without values: start over from what the server stored.
      onSuccess: (saved) => setRows(rowsFrom(saved)),
    })
  }

  /** Server validation messages say which variable and which rule; show them. */
  const error =
    save.error instanceof ApiError && save.error.status === 400
      ? save.error.message
      : save.isError
        ? errorMessage(save.error)
        : null

  return (
    <form
      onSubmit={handleSubmit}
      className="flex flex-col gap-4 rounded-xl border border-gray-alpha-150 p-4"
    >
      <BuildVariablesEditor
        rows={rows}
        onChange={setRows}
        disabled={save.isPending}
      />
      <p className="text-[13px] leading-[18px] text-secondary">{t.hint}</p>
      {error ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      <div>
        <Button type="submit" disabled={save.isPending}>
          {save.isPending ? <Spinner /> : null}
          {t.submit}
        </Button>
      </div>
    </form>
  )
}
