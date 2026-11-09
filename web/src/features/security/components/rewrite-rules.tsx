import { useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { FileInputIcon, PlusIcon, RouteIcon, Trash2Icon } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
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
import {
  addRewriteRule,
  getRewriteRules,
  importHtaccess,
  removeRewriteRule,
} from "../api"
import { useSecurityMutation } from "../hooks/use-security-mutation"
import type {
  HtaccessPreview,
  NewRewriteRule,
  RedirectStatus,
  RewriteAction,
  RewriteMatch,
  RewriteRuleView,
} from "../types"
import { Choice, Field, Toggle } from "./fields"

/** Rewrite rules of a domain: an ordered table, an add modal, a .htaccess import and a confirm
 * before removing. */
export function RewriteRules({ domainId }: { domainId: number }) {
  const t = useMessages(securityMessages)
  const errorMessage = useErrorMessage()
  const [adding, setAdding] = useState(false)
  const [importing, setImporting] = useState(false)
  const [removing, setRemoving] = useState<RewriteRuleView | null>(null)
  const query = useQuery({
    queryKey: ["security", "rewrites", domainId],
    queryFn: () => getRewriteRules(domainId),
  })
  const remove = useSecurityMutation((id: number) =>
    removeRewriteRule(domainId, id)
  )
  const columns: DataViewColumn<RewriteRuleView>[] = [
    {
      id: "position",
      header: "#",
      width: "max-content",
      cell: (r) => <MutedCell mono>{r.position}</MutedCell>,
    },
    {
      id: "rule",
      header: t.rewriteRule,
      width: "minmax(14rem,3fr)",
      hideable: false,
      cell: (r) => (
        <PrimaryCell
          icon={RouteIcon}
          title={
            <span className="font-mono" title={r.pattern}>
              {r.pattern}
            </span>
          }
          subtitle={
            <span
              className="font-mono"
              title={r.note ? `${r.target}\n${r.note}` : r.target}
            >
              → {r.target}
              {r.keep_query ? "" : ` · ${t.rewriteDropQuery}`}
            </span>
          }
        />
      ),
    },
    {
      id: "action",
      header: t.rewriteAction,
      width: "max-content",
      cell: (r) => (
        <div className="flex items-center gap-1.5">
          <Badge size="sm" variant="secondary">
            {t.rewriteKinds[r.match]}
          </Badge>
          <Badge size="sm" variant={r.status ? "info" : "default"}>
            {r.status ?? t.rewriteRewrite}
          </Badge>
        </div>
      ),
    },
    {
      id: "origin",
      header: t.rewriteOrigin,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (r) => <MutedCell mono>{r.note || t.blockManual}</MutedCell>,
    },
  ]
  const actions = (
    <div className="flex flex-wrap items-center gap-2">
      <Button variant="outline" onClick={() => setImporting(true)}>
        <FileInputIcon />
        {t.htaccessImport}
      </Button>
      <Button variant="outline" onClick={() => setAdding(true)}>
        <PlusIcon />
        {t.rewriteAdd}
      </Button>
    </div>
  )
  return (
    <section className="flex flex-col gap-3">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col gap-0.5">
          <h3 className="text-md font-medium text-foreground">{t.rewrites}</h3>
          <p className="text-sm text-secondary">{t.rewritesDescription}</p>
        </div>
        {actions}
      </header>
      <DataView
        id={`rewrite-rules-${domainId}`}
        query={query}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(r) => r.id}
        rowLabel={(r) => r.pattern}
        empty={{
          icon: <RouteIcon />,
          title: t.noRewrites.title,
          description: t.noRewrites.description,
          action: actions,
        }}
        rowActions={(r) => (
          <RowQuickAction
            label={t.rewriteRemove}
            icon={Trash2Icon}
            onClick={() => setRemoving(r)}
          />
        )}
      />
      <AddRewriteDialog
        domainId={domainId}
        open={adding}
        onClose={() => setAdding(false)}
      />
      {importing && (
        <ImportDialog domainId={domainId} onClose={() => setImporting(false)} />
      )}
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => {
          if (!next) {
            remove.reset()
            setRemoving(null)
          }
        }}
        title={t.rewriteRemoveTitle(removing?.pattern ?? "")}
        description={t.rewriteRemoveText}
        submitLabel={t.rewriteRemove}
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

const EMPTY: NewRewriteRule = {
  match: "exact",
  pattern: "/",
  action: "rewrite",
  target: "/",
  keep_query: true,
}

function AddRewriteDialog({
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
  const [form, setForm] = useState<NewRewriteRule>(EMPTY)
  const save = useSecurityMutation((v: NewRewriteRule) =>
    addRewriteRule(domainId, v)
  )
  const close = () => {
    save.reset()
    setForm(EMPTY)
    onClose()
  }
  const pattern = form.pattern.trim()
  const target = form.target.trim()
  const ready =
    (form.match === "regex"
      ? pattern.startsWith("^")
      : pattern.startsWith("/")) && target.length > 0
  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && close()}
      title={t.rewriteAdd}
      submitLabel={t.rewriteAdd}
      isPending={save.isPending}
      disabled={!ready}
      error={save.isError ? errorMessage(save.error) : null}
      onSubmit={() =>
        save.mutate(
          {
            ...form,
            pattern,
            target,
            status:
              form.action === "redirect" ? (form.status ?? 301) : undefined,
          },
          { onSuccess: close }
        )
      }
    >
      <Choice<RewriteMatch>
        label={t.rewriteMatch}
        value={form.match}
        options={[
          { value: "exact", label: t.rewriteExact },
          { value: "prefix", label: t.rewritePrefix },
          { value: "regex", label: t.rewriteRegex },
        ]}
        onChange={(match) =>
          setForm({
            ...form,
            match,
            pattern:
              match === "regex" && !form.pattern.startsWith("^")
                ? `^${form.pattern}`
                : match !== "regex"
                  ? form.pattern.replace(/^\^/, "")
                  : form.pattern,
          })
        }
      />
      <Field label={t.rewritePattern}>
        <Input
          className="font-mono"
          value={form.pattern}
          placeholder={
            form.match === "regex"
              ? "^/media/(.+)"
              : form.match === "prefix"
                ? "/media/"
                : "/secret-login"
          }
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => setForm({ ...form, pattern: e.target.value })}
        />
        <span className="text-xm font-normal text-secondary">
          {t.rewritePatternHelp[form.match]}
        </span>
      </Field>
      <Choice<RewriteAction>
        label={t.rewriteAction}
        value={form.action}
        options={[
          { value: "rewrite", label: t.rewriteRewrite },
          { value: "redirect", label: t.rewriteRedirect },
        ]}
        onChange={(action) => setForm({ ...form, action })}
      />
      {form.action === "redirect" && (
        <Choice<`${RedirectStatus}`>
          label={t.rewriteStatus}
          value={`${form.status ?? 301}` as `${RedirectStatus}`}
          options={(["301", "302", "307", "308"] as const).map((v) => ({
            value: v,
            label: v,
          }))}
          onChange={(v) =>
            setForm({ ...form, status: Number(v) as RedirectStatus })
          }
        />
      )}
      <Field label={t.rewriteTarget}>
        <Input
          className="font-mono"
          value={form.target}
          placeholder="/wp-content/uploads/$1"
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => setForm({ ...form, target: e.target.value })}
        />
        <span className="text-xm font-normal text-secondary">
          {t.rewriteTargetHelp}
        </span>
      </Field>
      <Toggle
        label={t.rewriteKeepQuery}
        value={form.keep_query}
        onChange={(keep_query) => setForm({ ...form, keep_query })}
      />
    </FormDialog>
  )
}

function ImportDialog({
  domainId,
  onClose,
}: {
  domainId: number
  onClose: () => void
}) {
  const t = useMessages(securityMessages)
  const errorMessage = useErrorMessage()
  // A preview is a POST (it reads the customer's files) but changes nothing.
  const preview = useQuery({
    queryKey: ["security", "htaccess-preview", domainId],
    queryFn: () => importHtaccess(domainId, false),
    gcTime: 0,
  })
  const apply = useSecurityMutation(() => importHtaccess(domainId, true))
  const p = preview.data
  const count = p ? p.rewrites.length + p.blocks.length : 0
  return (
    <FormDialog
      open
      onOpenChange={(next) => {
        if (!next) {
          apply.reset()
          onClose()
        }
      }}
      title={t.htaccessImport}
      description={t.htaccessDescription}
      submitLabel={t.htaccessApply(count)}
      isPending={apply.isPending}
      disabled={!p || count === 0}
      error={
        preview.isError
          ? errorMessage(preview.error)
          : apply.isError
            ? errorMessage(apply.error)
            : null
      }
      onSubmit={() => apply.mutate(undefined, { onSuccess: onClose })}
    >
      {preview.isPending ? (
        <p className="flex items-center gap-2 text-sm text-secondary">
          <Spinner />
          {t.htaccessLoading}
        </p>
      ) : p ? (
        <PreviewBody preview={p} />
      ) : null}
    </FormDialog>
  )
}

function PreviewBody({ preview: p }: { preview: HtaccessPreview }) {
  const t = useMessages(securityMessages)
  const empty = p.rewrites.length + p.blocks.length === 0
  return (
    <div className="flex max-h-[50vh] flex-col gap-4 overflow-y-auto text-sm">
      {empty && <p className="text-secondary">{t.htaccessNone}</p>}
      <PreviewList
        title={t.htaccessRewrites}
        lines={p.rewrites.map(
          (r) =>
            `${r.pattern} → ${r.target}${r.status ? ` (${r.status})` : ""}${
              r.keep_query ? "" : ` · ${t.rewriteDropQuery}`
            }`
        )}
      />
      <PreviewList
        title={t.htaccessBlocks}
        lines={p.blocks.map(
          (b) =>
            `${b.path}${b.extension ? ` (*.${b.extension})` : ""} → ${b.status}`
        )}
      />
      <PreviewList title={t.htaccessReview} lines={p.review} />
      <PreviewList title={t.htaccessSkipped} lines={p.skipped} />
      <PreviewList title={t.htaccessFiles} lines={p.files} />
    </div>
  )
}

function PreviewList({ title, lines }: { title: string; lines: string[] }) {
  if (lines.length === 0) {
    return null
  }
  return (
    <div className="flex flex-col gap-1.5">
      <h4 className="font-medium text-foreground">
        {title} ({lines.length})
      </h4>
      <ul className="flex flex-col gap-1 rounded-md bg-gray-alpha-100 p-2 font-mono text-xm break-all text-secondary">
        {lines.map((l, i) => (
          <li key={i}>{l}</li>
        ))}
      </ul>
    </div>
  )
}
