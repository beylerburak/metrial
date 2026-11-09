import { InfoIcon } from "lucide-react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionHeader } from "@/components/shared/section-card"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { usePhp, useUpdatePhp } from "../hooks/use-php"
import { phpMessages } from "../messages"
import { PhpSettingsForm } from "./php-settings-form"

type PhpSectionProps = {
  subscriptionId: number
  suspended: boolean
}

/** PHP card of the subscription page: on/off switch, version and settings form. */
export function PhpSection({ subscriptionId, suspended }: PhpSectionProps) {
  const t = useMessages(phpMessages)
  const query = usePhp(subscriptionId)
  const toggle = useUpdatePhp(subscriptionId)
  const errorMessage = useErrorMessage()

  function setEnabled(enabled: boolean) {
    toggle.mutate(
      { enabled },
      {
        onSuccess: () => toast.success(enabled ? t.enabled : t.disabled),
        onError: (error) => toast.error(errorMessage(error)),
      }
    )
  }

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={t.title}
        description={t.description}
        actions={
          query.data ? (
            <label className="flex items-center gap-2 text-sm font-medium">
              {toggle.isPending ? <Spinner /> : null}
              {t.toggle}
              <Switch
                checked={query.data.enabled}
                disabled={toggle.isPending}
                onCheckedChange={setEnabled}
              />
            </label>
          ) : null
        }
      />
      <QueryBoundary query={query} skeleton="lines">
        {(view) => (
          <div className="flex flex-col gap-8">
            {!view.enabled || suspended ? (
              <Callout
                icon={InfoIcon}
                lead={!view.enabled ? t.offNote : t.suspendedNote}
              />
            ) : null}
            {/* Remount on server changes so the form starts from what is stored. */}
            <PhpSettingsForm
              key={JSON.stringify(view)}
              subscriptionId={subscriptionId}
              view={view}
            />
          </div>
        )}
      </QueryBoundary>
    </section>
  )
}
