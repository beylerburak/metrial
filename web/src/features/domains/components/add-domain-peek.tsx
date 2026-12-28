import { TailscaleStatus } from "./tailscale-status"
import { GlobeIcon, PlusIcon } from "lucide-react"
import { useState } from "react"
import { useSearchParams } from "react-router"

import { FormSection } from "@/components/shared/form-section"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { readString } from "@/lib/form-data"

import { defaultWww } from "../apex"
import { useAddDomain } from "../hooks/use-domain-mutations"
import { useDomainError } from "../hooks/use-domain-error"
import { ADD_PARAM } from "../lib"
import { domainsMessages } from "../messages"
import type { NewDomain, RedirectCode } from "../types"

type Kind = NewDomain["kind"]
const KINDS: Kind[] = ["domain", "subdomain", "alias", "redirect"]

function toNewDomain(form: FormData, kind: Kind, www: boolean): NewDomain {
  const domain: NewDomain = {
    name: readString(form, "name"),
    kind,
    www,
  }
  // Left out unless asked: a domain serving a private one's files is private by itself.
  if (form.has("tailnet_only")) domain.tailnet_only = true
  if (kind === "redirect") {
    domain.redirect_url = readString(form, "redirect_url")
    domain.redirect_code = Number(
      readString(form, "redirect_code") || 301
    ) as RedirectCode
    domain.redirect_keep_path = form.has("redirect_keep_path")
  } else if (kind !== "alias" && readString(form, "docroot")) {
    domain.docroot = readString(form, "docroot")
  }
  return domain
}

type AddDomainPeekProps = {
  subscriptionId: number
  /** Subscription home shown in the docroot hint. */
  home: string
  disabled: boolean
  /** The project has no domain yet: this one becomes its address. */
  first: boolean
}

/** "Add domain" button and its side peek form; `?add=1` opens it. */
export function AddDomainPeek({
  subscriptionId,
  home,
  disabled,
  first,
}: AddDomainPeekProps) {
  const t = useMessages(domainsMessages)
  const f = t.form
  const mutation = useAddDomain(subscriptionId)
  const domainError = useDomainError()
  const [kind, setKind] = useState<Kind>("domain")
  const [name, setName] = useState("")
  // `null` until the user flips the switch: follows the apex rule of the typed name.
  const [wwwChoice, setWwwChoice] = useState<boolean | null>(null)
  const [params, setParams] = useSearchParams()
  const requested = params.get(ADD_PARAM) === "1"
  const [open, setOpen] = useState(requested)
  const [seen, setSeen] = useState(requested)
  if (requested !== seen) {
    setSeen(requested)
    if (requested) setOpen(true)
  }
  const handleOpenChange = (next: boolean) => {
    setOpen(next)
    if (next || !requested) return
    setParams(
      (current) => {
        const rest = new URLSearchParams(current)
        rest.delete(ADD_PARAM)
        return rest
      },
      { replace: true }
    )
  }
  const www = wwwChoice ?? defaultWww(name, kind)

  if (disabled) {
    return (
      <Button disabled title={t.limitReached}>
        <PlusIcon />
        {t.add}
      </Button>
    )
  }

  return (
    <SidePeekForm
      open={open}
      onOpenChange={handleOpenChange}
      icon={GlobeIcon}
      trigger={
        <Button>
          <PlusIcon />
          {t.add}
        </Button>
      }
      title={f.title}
      submitLabel={f.submit}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? domainError(mutation.error, { 400: f.invalid, 409: f.conflict })
          : null
      }
      onSubmit={(form) => mutation.mutateAsync(toNewDomain(form, kind, www))}
      onClose={() => {
        mutation.reset()
        setKind("domain")
        setName("")
        setWwwChoice(null)
      }}
    >
      <FormSection
        title={f.nameSection.title}
        description={first ? f.firstHint : f.nameSection.description}
      >
        <Field>
          <FieldLabel htmlFor="domain-name">{f.name}</FieldLabel>
          <Input
            id="domain-name"
            name="name"
            placeholder={f.namePlaceholder}
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            required
            autoFocus
            onChange={(e) => setName(e.target.value)}
          />
        </Field>
        {first ? null : (
          <Field>
            <FieldLabel htmlFor="domain-kind">{f.kind}</FieldLabel>
            <Select value={kind} onValueChange={(v) => setKind(v as Kind)}>
              <SelectTrigger id="domain-kind">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {KINDS.map((k) => (
                  <SelectItem key={k} value={k}>
                    {t.kinds[k]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <FieldDescription>{f.kindHints[kind]}</FieldDescription>
          </Field>
        )}
        <Field
          orientation="horizontal"
          className="items-center justify-between gap-6"
        >
          <div className="flex flex-col gap-1">
            <FieldLabel htmlFor="domain-www">{f.www}</FieldLabel>
            <FieldDescription>{f.wwwHint}</FieldDescription>
          </div>
          <Switch
            id="domain-www"
            checked={www}
            onCheckedChange={setWwwChoice}
          />
        </Field>
        <Field
          orientation="horizontal"
          className="items-center justify-between gap-6"
        >
          <div className="flex flex-col gap-1">
            <FieldLabel htmlFor="domain-private">{t.privacy.toggle}</FieldLabel>
            <FieldDescription>{t.privacy.hint}</FieldDescription>
          </div>
          <Switch id="domain-private" name="tailnet_only" />
        </Field>
        <TailscaleStatus />
      </FormSection>
      {first ? null : (
        <FormSection
          title={f.targetSection.title}
          description={f.targetSection.description}
        >
          {kind === "redirect" ? (
            <>
              <Field>
                <FieldLabel htmlFor="domain-redirect">
                  {f.redirectUrl}
                </FieldLabel>
                <Input
                  id="domain-redirect"
                  name="redirect_url"
                  type="url"
                  placeholder={f.redirectUrlPlaceholder}

                  autoComplete="off"
                  spellCheck={false}
                  required
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="domain-code">{f.redirectCode}</FieldLabel>
                <Select name="redirect_code" defaultValue="301">
                  <SelectTrigger id="domain-code">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="301">{f.permanent}</SelectItem>
                    <SelectItem value="302">{f.temporary}</SelectItem>
                    <SelectItem value="307">{f.temporaryKeep}</SelectItem>
                    <SelectItem value="308">{f.permanentKeep}</SelectItem>
                  </SelectContent>
                </Select>
              </Field>
              <Field
                orientation="horizontal"
                className="items-center justify-between gap-6"
              >
                <div className="flex flex-col gap-1">
                  <FieldLabel htmlFor="domain-keep-path">
                    {f.keepPath}
                  </FieldLabel>
                  <FieldDescription>{f.keepPathHint}</FieldDescription>
                </div>
                <Switch id="domain-keep-path" name="redirect_keep_path" />
              </Field>
            </>
          ) : kind === "alias" ? (
            <p className="text-sm text-secondary">{f.aliasDocroot}</p>
          ) : (
            <Field>
              <FieldLabel htmlFor="domain-docroot">{f.docroot}</FieldLabel>
              <Input
                id="domain-docroot"
                name="docroot"

                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
              />
              <FieldDescription>{f.docrootHint(home)}</FieldDescription>
            </Field>
          )}
        </FormSection>
      )}
    </SidePeekForm>
  )
}
