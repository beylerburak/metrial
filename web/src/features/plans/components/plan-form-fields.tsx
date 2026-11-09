import { FormSection } from "@/components/shared/form-section"
import { NumberField } from "@/components/shared/number-field"
import { useState } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import {
  containerTiersMessages,
  type PlanContainerTier,
} from "@/features/container-tiers"
import { useMessages } from "@/i18n"

import { usePhpVersions } from "../hooks/use-php-versions"
import { PLAN_DEFAULTS, toGigabytes } from "../lib/new-plan"
import { phpChoices } from "../lib/php-versions"
import { plansMessages } from "../messages"
import type { NewPlan, Plan } from "../types"

/**
 * The plan form's sections: a new plan starts from `defaults` (the server's built-in values,
 * else PLAN_DEFAULTS); editing prefills `plan`.
 */
export function PlanFormFields({
  plan,
  defaults,
}: {
  plan?: Plan
  defaults?: Partial<NewPlan>
}) {
  const t = useMessages(plansMessages)
  const f = t.form
  const d = { ...PLAN_DEFAULTS, ...defaults, ...plan }
  const [shell, setShell] = useState<string>(d.shell_access)
  const [tier, setTier] = useState<PlanContainerTier>(d.container_tier)
  const tiers = useMessages(containerTiersMessages)
  const phpVersions = usePhpVersions()
  const php = phpChoices(phpVersions.data, plan?.php_version)

  return (
    <>
      <FormSection title={f.general.title} description={f.general.description}>
        <Field>
          <FieldLabel htmlFor="name">{f.name}</FieldLabel>
          <Input
            id="name"
            name="name"
            placeholder={f.namePlaceholder}
            defaultValue={plan?.name ?? defaults?.name}
            required
            autoFocus
          />
        </Field>
      </FormSection>
      <FormSection
        title={f.resources.title}
        description={f.resources.description}
      >
        <div className="grid grid-cols-2 gap-4">
          <NumberField
            name="disk_gb"
            label={f.disk}
            step="any"
            defaultValue={toGigabytes(d.disk_mb)}
          />
          <NumberField
            name="traffic_gb"
            label={f.traffic}
            step="any"
            defaultValue={toGigabytes(d.traffic_mb)}
          />
        </div>
      </FormSection>
      <FormSection title={f.limits.title} description={f.limits.description}>
        <div className="grid grid-cols-3 gap-4">
          <NumberField
            name="max_domains"
            label={f.domains}
            defaultValue={d.max_domains}
          />
          <NumberField
            name="max_databases"
            label={f.databases}
            defaultValue={d.max_databases}
          />
          <NumberField
            name="max_mailboxes"
            label={f.mailboxes}
            defaultValue={d.max_mailboxes}
          />
        </div>
        <Field>
          <FieldLabel htmlFor="php_version">{f.php}</FieldLabel>
          <Select
            // The list arrives after the form opens: remount so the default follows it.
            key={`${php.selected}:${php.options.length}`}
            name="php_version"
            defaultValue={php.selected}
          >
            <SelectTrigger id="php_version">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {php.options.map(({ version, notInstalled }) => (
                <SelectItem key={version} value={version}>
                  <span>
                    PHP {version}
                    {notInstalled && (
                      <span className="text-secondary">
                        {" "}
                        · {f.phpNotInstalled}
                      </span>
                    )}
                  </span>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <FieldDescription>
            {plan ? t.edit.phpHint : f.phpHint}
          </FieldDescription>
          {!php.detected && !phpVersions.isPending && (
            <FieldDescription>{f.phpUndetected}</FieldDescription>
          )}
        </Field>
        <Field>
          <FieldTitle id="shell_access_label">{f.shell}</FieldTitle>
          <SegmentedControl
            aria-labelledby="shell_access_label"
            name="shell_access"
            fullWidth
            value={shell}
            onValueChange={setShell}
            options={[
              { value: "none", label: f.none },
              { value: "sftp", label: f.sftp },
              { value: "ssh", label: f.ssh },
            ]}
          />
        </Field>
      </FormSection>
      <FormSection
        title={f.processes.title}
        description={f.processes.description}
      >
        <div className="grid grid-cols-3 gap-4">
          <NumberField
            name="cpu_percent"
            label={f.cpu}
            defaultValue={d.cpu_percent}
          />
          <NumberField
            name="memory_mb"
            label={f.memory}
            defaultValue={d.memory_mb}
          />
          <NumberField
            name="tasks_max"
            label={f.tasks}
            defaultValue={d.tasks_max}
          />
        </div>
      </FormSection>
      <FormSection
        title={f.containers.title}
        description={f.containers.description}
      >
        <Field>
          <FieldLabel htmlFor="container_tier">{f.containers.tier}</FieldLabel>
          <Select
            name="container_tier"
            value={tier}
            onValueChange={(v) => setTier(v as PlanContainerTier)}
          >
            <SelectTrigger id="container_tier">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {(["standard", "extended"] as const).map((value) => (
                <SelectItem key={value} value={value}>
                  {tiers.tiers[value]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <FieldDescription>{tiers.hints[tier]}</FieldDescription>
          {plan ? (
            <FieldDescription>{f.containers.lowerHint}</FieldDescription>
          ) : null}
        </Field>
      </FormSection>
      <FormSection title={f.backups.title} description={f.backups.description}>
        <div className="grid grid-cols-2 gap-4">
          <NumberField
            name="backup_max_count"
            label={f.backups.count}
            defaultValue={d.backup_max_count}
          />
          <NumberField
            name="backup_max_mb"
            label={f.backups.size}
            defaultValue={d.backup_max_mb}
          />
        </div>
      </FormSection>
    </>
  )
}
