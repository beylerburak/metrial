import { FormSection } from "@/components/shared/form-section"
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
import { Textarea } from "@/components/ui/textarea"
import { EnvEditor, toEnv, toRows, type EnvRow } from "@/features/apps"
import type { EnvVar } from "@/features/apps"
import { useDomains } from "@/features/domains"
import { useMessages } from "@/i18n"

import { stacksMessages } from "../messages"
import type { Stack, StackSource, StackSourceInput } from "../types"

/** Form state shared by the create peek and the settings of a stack. */
export type SourceForm = {
  source: StackSource
  yaml: string
  domainId: string
  file: string
  env: EnvRow[]
}

export function emptySourceForm(): SourceForm {
  return {
    source: "raw",
    yaml: "",
    domainId: "",
    file: "compose.yaml",
    env: [],
  }
}

export function toSourceForm(stack: Stack): SourceForm {
  return {
    source: stack.source,
    yaml: stack.yaml ?? "",
    domainId: stack.site ? String(stack.site.domain_id) : "",
    file: stack.file || "compose.yaml",
    env: toRows(stack.env),
  }
}

/** Exactly one of `yaml` / `domain_id`, as the API wants it. */
export function toSourceInput(form: SourceForm): StackSourceInput {
  return form.source === "raw"
    ? { yaml: form.yaml }
    : { domain_id: Number(form.domainId), file: form.file.trim() }
}

export function sourceReady(form: SourceForm): boolean {
  return form.source === "raw"
    ? form.yaml.trim() !== ""
    : form.domainId !== "" && form.file.trim() !== ""
}

export function toEnvPayload(form: SourceForm): EnvVar[] {
  return toEnv(form.env)
}

type SourceFieldsProps = {
  subscriptionId: number
  value: SourceForm
  onChange: (value: SourceForm) => void
  /** Prefix for element ids (two forms can be mounted at once). */
  idPrefix: string
}

/** Compose source (pasted YAML or a file of a site's git release) and the environment. */
export function SourceFields({
  subscriptionId,
  value,
  onChange,
  idPrefix,
}: SourceFieldsProps) {
  const t = useMessages(stacksMessages)
  const f = t.form
  const domains = useDomains(subscriptionId)
  const sites = (domains.data ?? []).filter((d) => d.kind !== "redirect")
  const patch = (next: Partial<SourceForm>) => onChange({ ...value, ...next })

  return (
    <>
      <FormSection
        title={f.sourceSection.title}
        description={f.sourceSection.description}
      >
        <Field>
          <FieldTitle id={`${idPrefix}-source-label`}>{f.source}</FieldTitle>
          <SegmentedControl
            id={`${idPrefix}-source`}
            aria-labelledby={`${idPrefix}-source-label`}
            fullWidth
            value={value.source}
            onValueChange={(source) => patch({ source })}
            options={[
              { value: "raw", label: f.sources.raw },
              { value: "git", label: f.sources.git },
            ]}
          />
        </Field>
        {value.source === "raw" ? (
          <Field>
            <FieldLabel htmlFor={`${idPrefix}-yaml`}>{f.yaml}</FieldLabel>
            <Textarea
              id={`${idPrefix}-yaml`}
              value={value.yaml}
              onChange={(e) => patch({ yaml: e.target.value })}
              className="min-h-56 font-mono text-xs"
              placeholder={f.yamlPlaceholder}
              spellCheck={false}
              autoComplete="off"
              autoCapitalize="off"
            />
            <FieldDescription>{f.yamlHint}</FieldDescription>
          </Field>
        ) : (
          <>
            <Field>
              <FieldLabel htmlFor={`${idPrefix}-site`}>{f.site}</FieldLabel>
              <Select
                value={value.domainId}
                onValueChange={(domainId) => patch({ domainId })}
              >
                <SelectTrigger id={`${idPrefix}-site`}>
                  <SelectValue placeholder={f.sitePlaceholder} />
                </SelectTrigger>
                <SelectContent>
                  {sites.map((d) => (
                    <SelectItem key={d.id} value={String(d.id)}>
                      {d.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <FieldDescription>{f.siteHint}</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor={`${idPrefix}-file`}>{f.file}</FieldLabel>
              <Input
                id={`${idPrefix}-file`}
                value={value.file}
                onChange={(e) => patch({ file: e.target.value })}
                className="font-mono"
                placeholder="compose.yaml"
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
              />
              <FieldDescription>{f.fileHint}</FieldDescription>
            </Field>
          </>
        )}
      </FormSection>
      <FormSection
        title={f.envSection.title}
        description={f.envSection.description}
      >
        <EnvEditor rows={value.env} onChange={(env) => patch({ env })} />
      </FormSection>
    </>
  )
}
