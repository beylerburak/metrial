import { PackageCheckIcon, PackageIcon } from "lucide-react"
import { useState, type FormEvent } from "react"
import { Link } from "react-router"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { MetadataSection } from "@/components/shared/metadata-grid"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { CreatePlanDialog, usePlans } from "@/features/plans"
import { useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { useCreateDefaultPlan } from "../hooks/use-setup"
import { useSyncCounts } from "../hooks/use-sync-counts"
import { setupMessages } from "../messages"
import type { SetupStatus } from "../types"

/**
 * First plan: done when one exists; else the built-in defaults, one-click create with a name,
 * or "Customize…" opening the plans side peek prefilled with the same values.
 */
export function DefaultsStep({ step }: { step: SetupStatus["defaults"] }) {
  const t = useMessages(setupMessages)
  const d = t.defaults
  const localize = useLocalizedPath()
  const errorMessage = useErrorMessage()
  const { formatLimit, formatLimitMegabytes } = useFormatters()
  const plans = usePlans()
  useSyncCounts(plans.data?.length, step.plans)
  const create = useCreateDefaultPlan()
  const [name, setName] = useState(step.defaults.name)

  if (step.plans > 0) {
    return (
      <Callout
        icon={PackageCheckIcon}
        lead={d.existing(step.plans)}
        action={
          <Button variant="outline" size="sm" asChild>
            <Link to={localize("/plans")}>{d.openPlans}</Link>
          </Button>
        }
      />
    )
  }

  const v = step.defaults
  function submit(event: FormEvent) {
    event.preventDefault()
    create.mutate(name.trim(), {
      onSuccess: (plan) => toast.success(d.created(plan.name)),
    })
  }

  return (
    <>
      <Callout icon={PackageIcon} variant="caution" lead={d.none} />
      <MetadataSection
        title={d.values}
        items={[
          { label: d.disk, value: formatLimitMegabytes(v.disk_mb) },
          { label: d.traffic, value: formatLimitMegabytes(v.traffic_mb) },
          { label: d.domains, value: formatLimit(v.max_domains) },
          { label: d.databases, value: formatLimit(v.max_databases) },
          { label: d.mailboxes, value: formatLimit(v.max_mailboxes) },
          { label: d.php, value: v.php_version || d.phpNewest },
        ]}
      />
      <form onSubmit={submit} className="flex flex-col gap-4">
        <Field className="max-w-sm">
          <FieldLabel htmlFor="setup-plan-name">{d.name}</FieldLabel>
          <Input
            id="setup-plan-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            required
          />
        </Field>
        {create.isError ? (
          <p className="text-sm text-error">{errorMessage(create.error)}</p>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button type="submit" loading={create.isPending}>
            {d.create}
          </Button>
          <CreatePlanDialog
            defaults={{ ...v, name, php_version: undefined }}
            trigger={
              <Button type="button" variant="outline">
                {d.customize}
              </Button>
            }
          />
        </div>
      </form>
    </>
  )
}
