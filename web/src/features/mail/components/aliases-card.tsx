import { ForwardIcon, PencilIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Textarea } from "@/components/ui/textarea"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailMutations } from "../hooks/use-mail"
import { splitTargets } from "../lib/use-format-bytes"
import { mailMessages } from "../messages"
import type { MailAlias, MailDomain } from "../types"
import { FormDialog } from "./form-dialog"

type Panel = { kind: "create" } | { kind: "edit" | "remove"; id: number }

/** Aliases/forwarders of a subscription: list, add, edit targets, delete. */
export function AliasesCard({
  aliases,
  domains,
}: {
  aliases: MailAlias[]
  /** Domains with mail on. */
  domains: MailDomain[]
}) {
  const t = useMessages(mailMessages).aliases
  const [panel, setPanel] = useState<Panel | null>(null)
  const open =
    panel && panel.kind !== "create"
      ? aliases.find((a) => a.id === panel.id)
      : undefined
  const close = () => setPanel(null)

  const columns: DataViewColumn<MailAlias>[] = [
    {
      id: "address",
      header: t.columns.address,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (a) => <PrimaryCell icon={ForwardIcon} title={a.address} />,
      sortValue: (a) => a.address,
    },
    {
      id: "targets",
      header: t.columns.targets,
      width: "minmax(12rem,2fr)",
      cell: (a) => <MutedCell mono>{a.targets.join(", ")}</MutedCell>,
      sortValue: (a) => a.targets[0],
    },
    {
      id: "created",
      header: t.columns.created,
      width: "max-content",
      align: "right",
      hideBelow: "lg",
      defaultHidden: true,
      cell: (a) => <DateCell value={a.created_at} />,
      sortValue: (a) => a.created_at,
    },
  ]

  const filters: DataViewFilter<MailAlias>[] = [
    {
      id: "domain",
      label: t.filterDomain,
      pinned: true,
      options: (rows) => optionsFrom(rows, (a) => a.domain),
      value: (a) => a.domain,
    },
  ]

  return (
    <SectionCard
      title={t.title}
      description={t.description}
      as="ul"
      variant="bare"
      actions={
        <Button
          variant="outline"
          disabled={domains.length === 0}
          onClick={() => setPanel({ kind: "create" })}
        >
          <PlusIcon strokeWidth={1.5} />
          {t.add}
        </Button>
      }
    >
      <li>
        <DataView
          id="mail-aliases"
          urlPrefix="al"
          rows={aliases}
          columns={columns}
          filters={filters}
          getRowId={(a) => a.id}
          rowLabel={(a) => a.address}
          onRowClick={(a) => setPanel({ kind: "edit", id: a.id })}
          search={(a) => `${a.address} ${a.targets.join(" ")}`}
          searchPlaceholder={t.search}
          defaultSort={{ id: "address", desc: false }}
          pageSize={0}
          empty={{
            icon: <ForwardIcon />,
            title: t.emptyHero.title,
            description: t.emptyHero.description,
          }}
          rowActions={(a) => (
            <>
              <RowQuickAction
                label={t.edit}
                icon={PencilIcon}
                onClick={() => setPanel({ kind: "edit", id: a.id })}
              />
              <RowActionsMenu
                label={t.menu(a.address)}
                actions={[
                  {
                    label: t.edit,
                    icon: PencilIcon,
                    onSelect: () => setPanel({ kind: "edit", id: a.id }),
                  },
                  {
                    label: t.remove,
                    icon: Trash2Icon,
                    destructive: true,
                    onSelect: () => setPanel({ kind: "remove", id: a.id }),
                  },
                ]}
              />
            </>
          )}
        />
      </li>
      {panel?.kind === "create" && domains.length > 0 ? (
        <AliasDialog domains={domains} open onClose={close} />
      ) : null}
      {open && panel?.kind === "edit" ? (
        <AliasDialog domains={domains} alias={open} open onClose={close} />
      ) : null}
      {open ? (
        <RemoveAliasDialog
          alias={open}
          open={panel?.kind === "remove"}
          onClose={close}
        />
      ) : null}
    </SectionCard>
  )
}

function AliasDialog({
  domains,
  alias,
  open,
  onClose,
}: {
  domains: MailDomain[]
  alias?: MailAlias
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(mailMessages).alias
  const { createAlias, updateAlias } = useMailMutations()
  const mutation = alias ? updateAlias : createAlias
  const errorMessage = useErrorMessage()
  const [domainId, setDomainId] = useState(
    alias?.domain_id ?? domains[0]?.domain_id ?? 0
  )
  const [local, setLocal] = useState(alias?.local_part ?? "")
  const [targets, setTargets] = useState(alias?.targets.join("\n") ?? "")
  const domain = domains.find((d) => d.domain_id === domainId)
  const domainName = alias?.domain ?? domain?.name ?? ""

  function submit() {
    const list = splitTargets(targets)
    const done = { onSuccess: onClose }
    if (alias) {
      updateAlias.mutate({ id: alias.id, targets: list }, done)
    } else {
      createAlias.mutate(
        { domainId, localPart: local.trim(), targets: list },
        done
      )
    }
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => (next ? null : onClose())}
      title={alias ? t.editTitle : t.createTitle}
      description={t.description}
      submitLabel={t.submit}
      isPending={mutation.isPending}
      invalid={!local.trim() || splitTargets(targets).length === 0}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={submit}
    >
      {!alias && domains.length > 1 ? (
        <Field>
          <FieldLabel htmlFor="alias-domain">{t.domain}</FieldLabel>
          <Select
            value={String(domainId)}
            onValueChange={(v) => setDomainId(Number(v))}
          >
            <SelectTrigger id="alias-domain">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {domains.map((d) => (
                <SelectItem key={d.domain_id} value={String(d.domain_id)}>
                  {d.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      ) : null}
      <Field>
        <FieldLabel htmlFor="alias-local">{t.address}</FieldLabel>
        <InputGroup>
          <InputGroupInput
            id="alias-local"
            value={local}
            onChange={(e) => setLocal(e.target.value.toLowerCase())}

            placeholder="sales"
            maxLength={64}
            disabled={!!alias}
            autoComplete="off"
            spellCheck={false}
            required
            autoFocus={!alias}
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>@{domainName}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      </Field>
      <Field>
        <FieldLabel htmlFor="alias-targets">{t.targets}</FieldLabel>
        <Textarea
          id="alias-targets"
          value={targets}
          onChange={(e) => setTargets(e.target.value)}

          rows={4}
          placeholder={"info@example.com\nteam@example.org"}
          spellCheck={false}
          required
          autoFocus={!!alias}
        />
        <FieldDescription>{t.targetsHint}</FieldDescription>
      </Field>
    </FormDialog>
  )
}

function RemoveAliasDialog({
  alias,
  open,
  onClose,
}: {
  alias: MailAlias
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(mailMessages).removeAlias
  const { removeAlias } = useMailMutations()
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => (next ? null : onClose())}
      title={t.title}
      description={t.description(alias.address)}
      submitLabel={t.submit}
      destructive
      isPending={removeAlias.isPending}
      error={removeAlias.isError ? errorMessage(removeAlias.error) : null}
      onConfirm={() => removeAlias.mutate(alias.id, { onSuccess: onClose })}
    />
  )
}
