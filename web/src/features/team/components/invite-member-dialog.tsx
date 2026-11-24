import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { SegmentedControl } from "@/components/shared/segmented-control"
import type { LoginInvite } from "@/features/customers"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useCreateTeamMember } from "../hooks/use-team"
import { teamMessages } from "../messages"
import type { TeamRole } from "../types"

type Mode = "invite" | "password"

const ROLES: TeamRole[] = ["admin", "staff"]

/** Modal to invite a team member: name, email, role, and an invite link or a password. */
export function InviteMemberDialog({
  open,
  onOpenChange,
  onInvite,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Called with the link when the server created an invite. */
  onInvite: (invite: LoginInvite, email: string) => void
}) {
  const t = useMessages(teamMessages)
  const d = t.addDialog
  const errorMessage = useErrorMessage()
  const mutation = useCreateTeamMember()
  const [name, setName] = useState("")
  const [email, setEmail] = useState("")
  const [role, setRole] = useState<TeamRole>("staff")
  const [mode, setMode] = useState<Mode>("invite")
  const [password, setPassword] = useState("")

  function close(next: boolean) {
    if (!next) {
      mutation.reset()
      setName("")
      setEmail("")
      setRole("staff")
      setMode("invite")
      setPassword("")
    }
    onOpenChange(next)
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={d.title}
      description={d.description}
      submitLabel={d.submit}
      isPending={mutation.isPending}
      disabled={mode === "password" && password.length < 8}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: d.duplicate })
          : null
      }
      onSubmit={() =>
        mutation.mutate(
          {
            name: name.trim(),
            email: email.trim(),
            role,
            ...(mode === "password" ? { password } : {}),
          },
          {
            onSuccess: ({ user, invite }) => {
              toast.success(d.added(user.name))
              close(false)
              if (invite) onInvite(invite, user.email)
            },
          }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="member-name">{d.name}</FieldLabel>
        <Input
          id="member-name"
          required
          autoFocus
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="member-email">{d.email}</FieldLabel>
        <Input
          id="member-email"
          type="email"
          required
          placeholder={d.emailPlaceholder}
          value={email}
          onChange={(event) => setEmail(event.target.value)}
        />
      </Field>
      <Field>
        <FieldTitle id="member-role-label">{d.role}</FieldTitle>
        <SegmentedControl
          id="member-role"
          aria-labelledby="member-role-label"
          fullWidth
          value={role}
          onValueChange={setRole}
          options={ROLES.map((value) => ({
            value,
            label: t.roles[value],
          }))}
        />
        {ROLES.map((value) => (
          <FieldDescription
            key={value}
            className={value === role ? "text-foreground" : undefined}
          >
            <span className="font-medium">{t.roles[value]}:</span>{" "}
            {t.roleHints[value]}
          </FieldDescription>
        ))}
      </Field>
      <Field>
        <FieldTitle id="member-access-label">{d.access}</FieldTitle>
        <SegmentedControl
          id="member-access"
          aria-labelledby="member-access-label"
          fullWidth
          value={mode}
          onValueChange={setMode}
          options={[
            { value: "invite", label: d.invite },
            { value: "password", label: d.setPassword },
          ]}
        />
        {mode === "invite" ? (
          <FieldDescription>{d.inviteHint}</FieldDescription>
        ) : null}
      </Field>
      {mode === "password" ? (
        <Field>
          <FieldLabel htmlFor="member-password">{d.password}</FieldLabel>
          <Input
            id="member-password"
            type="password"
            autoComplete="new-password"
            minLength={8}
            required
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
          <FieldDescription>{d.passwordHint}</FieldDescription>
        </Field>
      ) : null}
    </FormDialog>
  )
}
