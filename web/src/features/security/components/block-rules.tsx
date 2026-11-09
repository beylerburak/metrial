import { useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { BanIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { FormDialog } from "@/components/shared/form-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { securityMessages } from "../messages"
import { addBlockRule, getBlockRules, removeBlockRule } from "../api"
import { useSecurityMutation } from "../hooks/use-security-mutation"
import type { BlockMatch, BlockRuleView, NewBlockRule } from "../types"
import { Choice, Field } from "./fields"

/** Block-path rules of a domain: a table, an add modal and a confirm before unblocking. */
export function BlockRules({ domainId }: { domainId: number }) {
  const t = useMessages(securityMessages)
  const errorMessage = useErrorMessage()
  const [adding, setAdding] = useState(false)
  const [removing, setRemoving] = useState<BlockRuleView | null>(null)
  const query = useQuery({
    queryKey: ["security", "blocks", domainId],
    queryFn: () => getBlockRules(domainId),
  })
  const remove = useSecurityMutation((id: number) =>
    removeBlockRule(domainId, id)
  )
  const columns: DataViewColumn<BlockRuleView>[] = [
    {
      id: "path",
      header: t.blockPath,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (r) => (
        <PrimaryCell
          icon={BanIcon}
          title={r.path}
          subtitle={`${r.match === "exact" ? t.blockExact : t.blockPrefix} · ${
            r.extension ? t.blockFiles(r.extension) : t.blockAnyFile
          }`}
        />
      ),
    },
    {
      id: "status",
      header: t.blockStatus,
      width: "max-content",
      cell: (r) => (
        <Badge size="sm" variant="destructive">
          {r.status}
        </Badge>
      ),
    },
    {
      id: "origin",
      header: t.blockOrigin,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (r) => <MutedCell mono>{r.note || t.blockManual}</MutedCell>,
    },
  ]
  const add = (
    <Button variant="outline" onClick={() => setAdding(true)}>
      <PlusIcon />
      {t.blockAdd}
    </Button>
  )
  return (
    <section className="flex flex-col gap-3">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col gap-0.5">
          <h3 className="text-md font-medium text-foreground">{t.blocks}</h3>
          <p className="text-sm text-secondary">{t.blocksDescription}</p>
        </div>
        {add}
      </header>
      <DataView
        id={`block-rules-${domainId}`}
        query={query}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(r) => r.id}
        rowLabel={(r) => r.path}
        empty={{
          icon: <BanIcon />,
          title: t.noBlocks.title,
          description: t.noBlocks.description,
          action: add,
        }}
        rowActions={(r) => (
          <RowQuickAction
            label={t.blockRemove}
            icon={Trash2Icon}
            onClick={() => setRemoving(r)}
          />
        )}
      />
      <AddBlockDialog
        domainId={domainId}
        open={adding}
        onClose={() => setAdding(false)}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => {
          if (!next) {
            remove.reset()
            setRemoving(null)
          }
        }}
        title={t.blockRemoveTitle(removing?.path ?? "")}
        description={t.blockRemoveText}
        submitLabel={t.blockRemove}
        destructive
        isPending={remove.isPending}
        error={remove.isError ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(removing.id, { onSuccess: () => setRemoving(null) })
        }
      />
    </section>
  )
}

const EMPTY: NewBlockRule = { path: "/", match: "exact", status: 404 }

function AddBlockDialog({
  domainId,
  open,
  onClose,
}: {
  domainId: number
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(securityMessages)
  const errorMessage = useErrorMessage()
  const [form, setForm] = useState<NewBlockRule>(EMPTY)
  const save = useSecurityMutation((v: NewBlockRule) =>
    addBlockRule(domainId, v)
  )
  const close = () => {
    save.reset()
    setForm(EMPTY)
    onClose()
  }
  const path = form.path.trim()
  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && close()}
      title={t.blockAdd}
      submitLabel={t.blockAdd}
      isPending={save.isPending}
      disabled={!path.startsWith("/")}
      error={save.isError ? errorMessage(save.error) : null}
      onSubmit={() =>
        save.mutate(
          {
            ...form,
            path,
            extension:
              form.match === "prefix" && form.extension?.trim()
                ? form.extension.trim().toLowerCase()
                : undefined,
          },
          { onSuccess: close }
        )
      }
    >
      <Field label={t.blockPath}>
        <Input
          value={form.path}
          placeholder="/wp-login.php"
          autoComplete="off"
          onChange={(e) => setForm({ ...form, path: e.target.value })}
        />
        <span className="text-xm font-normal text-secondary">
          {t.blockPathHelp}
        </span>
      </Field>
      <Choice<BlockMatch>
        label={t.blockMatch}
        value={form.match}
        options={[
          { value: "exact", label: t.blockExact },
          { value: "prefix", label: t.blockPrefix },
        ]}
        onChange={(match) => setForm({ ...form, match })}
      />
      {form.match === "prefix" && (
        <Field label={t.blockExtension}>
          <Input
            value={form.extension ?? ""}
            placeholder="php"
            autoComplete="off"
            onChange={(e) => setForm({ ...form, extension: e.target.value })}
          />
          <span className="text-xm font-normal text-secondary">
            {t.blockExtensionHelp}
          </span>
        </Field>
      )}
      <Choice<"403" | "404">
        label={t.blockStatus}
        value={String(form.status) as "403" | "404"}
        options={[
          { value: "404", label: "404 Not Found" },
          { value: "403", label: "403 Forbidden" },
        ]}
        onChange={(v) => setForm({ ...form, status: v === "403" ? 403 : 404 })}
      />
    </FormDialog>
  )
}
