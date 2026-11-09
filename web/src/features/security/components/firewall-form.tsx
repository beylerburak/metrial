import { useState } from "react"
import {
  FlameIcon,
  PencilIcon,
  PlusIcon,
  TimerIcon,
  Trash2Icon,
  TriangleAlertIcon,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { Badge } from "@/components/ui/badge"
import { Switch } from "@/components/ui/switch"
import { Callout } from "@/components/shared/callout"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { FormDialog } from "@/components/shared/form-dialog"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { securityMessages } from "../messages"
import { applyFirewall, confirmFirewall } from "../api"
import { useSecurityMutation } from "../hooks/use-security-mutation"
import type { FirewallView, Rule } from "../types"
import { NumberField, Lines, compact } from "./fields"
import { RuleDialog } from "./rule-dialog"

type Editing = { index: number | null; rule: Rule | null } | null

/**
 * The firewall (docs/ui.md): switches and panel access as settings rows, the custom rules as a
 * table. Edits collect in a draft; "Apply with 60s rollback" sends it.
 */
export function FirewallForm({ view }: { view: FirewallView }) {
  const t = useMessages(securityMessages)
  const [form, setForm] = useState(view.settings)
  const [rule, setRule] = useState<Editing>(null)
  const [dialog, setDialog] = useState<"port" | "allow" | null>(null)
  const [port, setPort] = useState(form.panel_port)
  const [allow, setAllow] = useState(form.panel_allowlist)
  const apply = useSecurityMutation(applyFirewall),
    confirm = useSecurityMutation(confirmFirewall)
  const dirty = JSON.stringify(form) !== JSON.stringify(view.settings)

  const columns: DataViewColumn<Rule & { index: number }>[] = [
    {
      id: "port",
      header: t.port,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (r) => (
        <PrimaryCell
          icon={FlameIcon}
          title={`${t.port} ${r.port}`}
          subtitle={`${r.protocol.toUpperCase()} · ${r.cidr}`}
        />
      ),
    },
    {
      id: "protocol",
      header: t.protocol,
      width: "max-content",
      hideBelow: "md",
      cell: (r) => <MutedCell>{r.protocol.toUpperCase()}</MutedCell>,
    },
    {
      id: "cidr",
      header: t.cidr,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (r) => <MutedCell mono>{r.cidr}</MutedCell>,
    },
    {
      id: "action",
      header: t.action,
      width: "max-content",
      cell: (r) => (
        <Badge
          size="sm"
          variant={r.action === "deny" ? "destructive" : "success"}
        >
          {r.action === "deny" ? t.deny : t.allow}
        </Badge>
      ),
    },
  ]
  const allRules = form.rules.map((r, index) => ({ ...r, index }))

  return (
    <div className="flex flex-col gap-8">
      {view.pending && (
        <Callout
          icon={TimerIcon}
          lead={t.pendingLead}
          action={
            <Button
              variant="outline"
              size="sm"
              disabled={confirm.isPending}
              onClick={() => confirm.mutate(view.pending!)}
            >
              {t.confirm}
            </Button>
          }
        >
          {t.pending}
        </Callout>
      )}
      {dirty && !view.pending && (
        <Callout
          icon={TriangleAlertIcon}
          variant="caution"
          lead={t.unsavedLead}
          action={
            <div className="flex gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={apply.isPending}
                onClick={() => setForm(view.settings)}
              >
                {t.reset}
              </Button>
              <Button
                size="sm"
                disabled={apply.isPending}
                onClick={() =>
                  apply.mutate({
                    ...form,
                    panel_allowlist: compact(form.panel_allowlist),
                  })
                }
              >
                {apply.isPending ? <Spinner /> : null}
                {t.apply}
              </Button>
            </div>
          }
        >
          {t.unsaved}
        </Callout>
      )}
      <SettingsRows>
        <SettingsRow
          title={t.enabled}
          description={t.enabledDescription}
          action={
            <Switch
              aria-label={t.enabled}
              checked={form.enabled}
              onCheckedChange={(enabled) => setForm({ ...form, enabled })}
            />
          }
        />
        <SettingsRow
          title={t.mail}
          description={t.mailDescription}
          action={
            <Switch
              aria-label={t.mail}
              checked={form.mail}
              onCheckedChange={(mail) => setForm({ ...form, mail })}
            />
          }
        />
        <SettingsRow
          title={t.panelPort}
          description={<span className="tabular-nums">{form.panel_port}</span>}
          action={
            <Button
              variant="outline"
              onClick={() => {
                setPort(form.panel_port)
                setDialog("port")
              }}
            >
              {t.change}
            </Button>
          }
        />
        <SettingsRow
          title={t.panelAllowTitle}
          description={
            form.panel_allowlist.length > 0 ? (
              <span className="tabular-nums">
                {form.panel_allowlist.join(", ")}
              </span>
            ) : (
              t.panelAllowEmpty
            )
          }
          action={
            <Button
              variant="outline"
              onClick={() => {
                setAllow(form.panel_allowlist)
                setDialog("allow")
              }}
            >
              {t.change}
            </Button>
          }
        />
      </SettingsRows>
      <section className="flex flex-col gap-3">
        <header className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-md font-medium text-foreground">{t.rules}</h2>
          <Button onClick={() => setRule({ index: null, rule: null })}>
            <PlusIcon />
            {t.add}
          </Button>
        </header>
        <DataView
          id="firewall-rules"
          rows={allRules}
          columns={columns}
          toolbar={false}
          pageSize={0}
          getRowId={(r) => r.index}
          rowLabel={(r) => `${t.port} ${r.port}`}
          empty={{
            icon: <FlameIcon />,
            title: t.noRules.title,
            description: t.noRules.description,
            action: (
              <Button onClick={() => setRule({ index: null, rule: null })}>
                <PlusIcon />
                {t.add}
              </Button>
            ),
          }}
          rowActions={(r) => (
            <>
              <RowQuickAction
                label={t.edit}
                icon={PencilIcon}
                onClick={() =>
                  setRule({
                    index: r.index,
                    rule: {
                      port: r.port,
                      protocol: r.protocol,
                      cidr: r.cidr,
                      action: r.action,
                    },
                  })
                }
              />
              <RowActionsMenu
                label={`${t.port} ${r.port}`}
                actions={[
                  {
                    label: t.edit,
                    icon: PencilIcon,
                    onSelect: () =>
                      setRule({
                        index: r.index,
                        rule: {
                          port: r.port,
                          protocol: r.protocol,
                          cidr: r.cidr,
                          action: r.action,
                        },
                      }),
                  },
                  {
                    label: t.remove,
                    icon: Trash2Icon,
                    destructive: true,
                    onSelect: () =>
                      setForm({
                        ...form,
                        rules: form.rules.filter((_, n) => n !== r.index),
                      }),
                  },
                ]}
              />
            </>
          )}
        />
      </section>
      {(apply.isError || confirm.isError) && (
        <p role="alert" className="text-sm text-error">
          {t.error}
        </p>
      )}
      <RuleDialog
        open={rule !== null}
        rule={rule?.rule ?? null}
        onClose={() => setRule(null)}
        onSubmit={(next) =>
          setForm({
            ...form,
            rules:
              rule?.index == null
                ? [...form.rules, next]
                : form.rules.map((x, n) => (n === rule.index ? next : x)),
          })
        }
      />
      <FormDialog
        open={dialog === "port"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={t.panelPort}
        submitLabel={t.save}
        isPending={false}
        disabled={port < 1}
        onSubmit={() => {
          setForm({ ...form, panel_port: port })
          setDialog(null)
        }}
      >
        <NumberField label={t.panelPort} value={port} onChange={setPort} />
      </FormDialog>
      <FormDialog
        open={dialog === "allow"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={t.panelAllowTitle}
        description={t.panelAllowHelp}
        submitLabel={t.save}
        isPending={false}
        onSubmit={() => {
          setForm({ ...form, panel_allowlist: compact(allow) })
          setDialog(null)
        }}
      >
        <Lines label={t.panelAllow} value={allow} onChange={setAllow} />
      </FormDialog>
    </div>
  )
}
