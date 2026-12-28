import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useProjectPlans, useSetProjectPlan } from "../hooks/use-plans"
import { planMessages } from "../plan-messages"

export function ProjectPlans({ project }: { project: number }) {
  const { membership: t } = useMessages(planMessages)
  const errorMessage = useErrorMessage()
  const plans = useProjectPlans(project)
  const change = useSetProjectPlan(project)
  const error = change.error ?? plans.error

  return (
    <SectionCard title={t.title} description={t.description} variant="flat">
      {error ? (
        <p role="alert" className="text-sm text-error">
          {errorMessage(error)}
        </p>
      ) : null}
      {plans.data?.length === 0 ? (
        <p className="text-sm text-secondary">{t.empty}</p>
      ) : null}
      <SettingsRows>
        {plans.data?.map((plan) => (
          <SettingsRow
            key={plan.id}
            title={plan.name}
            description={[
              plan.panel_only
                ? t.panelOnly
                : plan.last_project
                  ? t.lastProject
                  : plan.included && !plan.has_content
                    ? t.noContent
                    : plan.included
                      ? t.included
                      : t.excluded,
              plan.enabled ? null : t.disabled,
            ]
              .filter(Boolean)
              .join(" · ")}
            action={
              <Switch
                aria-label={t.switchLabel(plan.name)}
                checked={plan.included}
                disabled={
                  change.isPending || plan.panel_only || plan.last_project
                }
                onCheckedChange={(included) =>
                  change.mutate({ plan: plan.id, included })
                }
              />
            }
          />
        ))}
      </SettingsRows>
    </SectionCard>
  )
}
