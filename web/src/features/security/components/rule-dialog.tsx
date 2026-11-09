import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { securityMessages } from "../messages"
import type { Rule } from "../types"
import { Choice, Field, NumberField } from "./fields"

/** Add or edit one custom firewall rule; the result goes into the form's draft. */
export function RuleDialog({
  open,
  rule,
  onClose,
  onSubmit,
}: {
  open: boolean
  /** The rule being edited; `null` adds a new one. */
  rule: Rule | null
  onClose: () => void
  onSubmit: (rule: Rule) => void
}) {
  const t = useMessages(securityMessages)
  return (
    <RuleDialogBody
      key={open ? JSON.stringify(rule) : "closed"}
      open={open}
      rule={rule}
      title={rule ? t.editRule : t.add}
      submitLabel={rule ? t.save : t.add}
      onClose={onClose}
      onSubmit={onSubmit}
    />
  )
}

function RuleDialogBody({
  open,
  rule,
  title,
  submitLabel,
  onClose,
  onSubmit,
}: {
  open: boolean
  rule: Rule | null
  title: string
  submitLabel: string
  onClose: () => void
  onSubmit: (rule: Rule) => void
}) {
  const t = useMessages(securityMessages)
  const [form, setForm] = useState<Rule>(
    rule ?? { port: 80, protocol: "tcp", cidr: "0.0.0.0/0", action: "allow" }
  )
  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && onClose()}
      title={title}
      submitLabel={submitLabel}
      isPending={false}
      disabled={!form.cidr.trim() || form.port < 1}
      onSubmit={() => {
        onSubmit({ ...form, cidr: form.cidr.trim() })
        onClose()
      }}
    >
      <NumberField
        label={t.port}
        value={form.port}
        onChange={(port) => setForm({ ...form, port })}
      />
      <Field label={t.cidr}>
        <Input
          value={form.cidr}
          onChange={(e) => setForm({ ...form, cidr: e.target.value })}
        />
      </Field>
      <Choice
        label={t.protocol}
        value={form.protocol === "udp" ? "udp" : "tcp"}
        options={[
          { value: "tcp", label: "TCP" },
          { value: "udp", label: "UDP" },
        ]}
        onChange={(protocol) => setForm({ ...form, protocol })}
      />
      <Choice
        label={t.action}
        value={form.action === "deny" ? "deny" : "allow"}
        options={[
          { value: "allow", label: t.allow },
          { value: "deny", label: t.deny },
        ]}
        onChange={(action) => setForm({ ...form, action })}
      />
    </FormDialog>
  )
}
