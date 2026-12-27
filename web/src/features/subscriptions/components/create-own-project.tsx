import { LayersIcon } from "lucide-react"
import { useNavigate } from "react-router"

import { CreateSidePeek } from "@/components/shared/create-side-peek"
import { FormSection } from "@/components/shared/form-section"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useLocalizedPath, useMessages } from "@/i18n"

import {
  useCreateOwnProject,
  type CreatedProject,
} from "../hooks/use-create-own-project"
import { toOwnProject } from "../lib/subscription-form"
import { subscriptionsMessages } from "../messages"
import { DomainField, PhpField } from "./subscription-form-fields"

/** "New project" of the own view: a domain and, optionally, the repository it deploys from. */
export function CreateOwnProject() {
  const t = useMessages(subscriptionsMessages)
  const { own: o, form: f } = t
  const mutation = useCreateOwnProject()
  const navigate = useNavigate()
  const localize = useLocalizedPath()

  function open({ project, gitDomainId }: CreatedProject) {
    const tab = gitDomainId === null ? "" : `?tab=domains&git=${gitDomainId}`
    void navigate(localize(`/projects/${project.id}${tab}`))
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
      duplicateMessage={f.duplicate}
    >
      <FormSection
        title={f.domainSection.title}
        description={f.domainSection.description}
      >
        <DomainField />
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
      <FormSection
        title={f.hostingSection.title}
        description={f.hostingSection.description}
      >
        <PhpField hint={o.phpHint} />
      </FormSection>
    </CreateSidePeek>
  )
}
