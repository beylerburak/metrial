import { BoxIcon, CodeXmlIcon, GlobeIcon, LayersIcon } from "lucide-react"
import { useState } from "react"
import { useNavigate } from "react-router"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { FormSection } from "@/components/shared/form-section"
import { SectionHeader } from "@/components/shared/section-card"
import { OptionCards } from "@/components/shared/option-cards"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Switch } from "@/components/ui/switch"
import { useIsAdmin } from "@/features/auth"
import { Input } from "@/components/ui/input"
import { useLocalizedPath, useMessages } from "@/i18n"

import {
  useCreateOwnProject,
  type CreatedProject,
} from "../hooks/use-create-own-project"
import { toOwnProject } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import type { ProjectKind } from "../types"
import { ProjectNameField } from "./subscription-form-fields"

/** Where a new project opens: at the next thing to do for what it publishes. */
function nextStep({ kind, gitDomainId }: CreatedProject): string {
  // The repository's deploy key comes first.
  if (gitDomainId !== null) return `?tab=domains&git=${gitDomainId}`
  if (kind === "container") return "?tab=services&new=stack"
  return kind === "web" ? "?tab=deploy" : ""
}

/** "New project" of the own view: its name, what it publishes and, optionally, a domain and a repository. */
export function CreateOwnProject() {
  const t = useMessages(subscriptionsMessages)
  const { own: o, form: f } = t
  const mutation = useCreateOwnProject()
  const isAdmin = useIsAdmin()
  const navigate = useNavigate()
  const localize = useLocalizedPath()

  const [kind, setKind] = useState<ProjectKind>("container")

  function open(created: CreatedProject) {
    void navigate(
      localize(`/projects/${created.project.id}${nextStep(created)}`)
    )
  }

  return (
    <CreateSidePeek
      mutation={mutation}
      toPayload={toOwnProject}
      onCreated={open}
      icon={LayersIcon}
      triggerLabel={t.add}
      title={f.title}
      submitLabel={f.submit}
      duplicateMessage={o.duplicate}
    >
      <FormSection
        title={o.nameSection.title}
        description={o.nameSection.description}
      >
        <ProjectNameField required autoFocus />
        {isAdmin ? (
          <Field orientation="horizontal">
            <div className="flex flex-col gap-1">
              <FieldLabel htmlFor="create-admin-only">{t.adminOnly.title}</FieldLabel>
              <FieldDescription id="create-admin-only-hint">{t.adminOnly.on}</FieldDescription>
            </div>
            <Switch id="create-admin-only" name="admin_only" aria-describedby="create-admin-only-hint" />
          </Field>
        ) : null}
      </FormSection>
      <section className="flex flex-col gap-3">
        <SectionHeader
          title={o.kind.title}
          description={o.kind.description}
          as="h3"
        />
        <OptionCards
          name="kind"
          aria-label={o.kind.title}
          value={kind}
          onValueChange={setKind}
          options={[
            { value: "container", icon: BoxIcon, ...o.kind.container },
            { value: "web", icon: GlobeIcon, ...o.kind.web },
            { value: "php", icon: CodeXmlIcon, ...o.kind.php },
          ]}
        />
      </section>
      <FormSection
        title={f.domainSection.title}
        description={o.domainSection.description}
      >
        <Field>
          <FieldLabel htmlFor="domain">{f.domain}</FieldLabel>
          <Input
            id="domain"
            name="domain"
            placeholder={f.domainPlaceholder}
            autoCapitalize="none"
            autoComplete="off"
            spellCheck={false}
          />
          <FieldDescription>{f.domainHint}</FieldDescription>
        </Field>
      </FormSection>
      <FormSection
        title={o.gitSection.title}
        description={o.gitSection.description}
      >
        <Field>
          <FieldLabel htmlFor="git_url">{o.gitUrl}</FieldLabel>
          <Input
            id="git_url"
            name="git_url"
            placeholder="git@github.com:owner/app.git"
            autoCapitalize="none"
            spellCheck={false}
          />
          <FieldDescription>{o.gitUrlHint}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel htmlFor="git_branch">{o.gitBranch}</FieldLabel>
          <Input
            id="git_branch"
            name="git_branch"
            placeholder="main"
            autoCapitalize="none"
            spellCheck={false}
          />
        </Field>
      </FormSection>
    </CreateSidePeek>
  )
}
