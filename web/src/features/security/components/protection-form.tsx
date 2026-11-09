import { useQuery } from "@tanstack/react-query"
import { useState } from "react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { securityMessages } from "../messages"
import {
  getProtection,
  setProtection,
  getBasicAuth,
  setBasicAuth,
  removeBasicAuth,
} from "../api"
import { useSecurityMutation } from "../hooks/use-security-mutation"
import type { Protection } from "../types"
import { BlockRules } from "./block-rules"
import { RewriteRules } from "./rewrite-rules"
import {
  Field,
  Choice,
  Toggle,
  Lines,
  NumberField,
  FormFooter,
  compact,
} from "./fields"
export function ProtectionForm({ domainId }: { domainId: number }) {
  const t = useMessages(securityMessages)
  const query = useQuery({
    queryKey: ["security", "protect", domainId],
    queryFn: () => getProtection(domainId),
  })
  if (query.isError) return <p role="alert">{t.error}</p>
  return query.data ? (
    <ProtectionEditor key={domainId} domainId={domainId} initial={query.data} />
  ) : (
    <p>{t.loading}</p>
  )
}
function ProtectionEditor({
  domainId,
  initial,
}: {
  domainId: number
  initial: Protection
}) {
  const t = useMessages(securityMessages),
    [form, setForm] = useState(initial)
  const [paths, setPaths] = useState(["/"]),
    [username, setUsername] = useState(""),
    [password, setPassword] = useState("")
  const save = useSecurityMutation((v: Protection) =>
    setProtection(domainId, v)
  )
  const auth = useQuery({
    queryKey: ["security", "auth", domainId],
    queryFn: () => getBasicAuth(domainId),
  })
  const authSave = useSecurityMutation(() =>
    setBasicAuth(domainId, { paths: compact(paths), username, password }).then(
      (v) => {
        setPassword("")
        return v
      }
    )
  )
  const authRemove = useSecurityMutation(() => removeBasicAuth(domainId))
  return (
    <div className="flex flex-col gap-4">
      <Choice
        label={t.level}
        value={form.level}
        options={(["off", "normal", "strict", "custom"] as const).map((v) => ({
          value: v,
          label: t[v],
        }))}
        onChange={(level) =>
          setForm(
            level === "custom"
              ? {
                  ...form,
                  level,
                  rate: form.rate ?? 30,
                  burst: form.burst ?? 120,
                }
              : { ...form, level }
          )
        }
      />
      <p className="-mt-2 text-sm text-muted-foreground">
        {t.levelHint[form.level] ?? ""}
      </p>
      {form.level === "custom" && (
        <div className="grid gap-4 sm:grid-cols-2">
          <NumberField
            label={t.rate}
            value={form.rate ?? 30}
            onChange={(rate) => setForm({ ...form, rate })}
          />
          <NumberField
            label={t.burst}
            value={form.burst ?? 120}
            onChange={(burst) => setForm({ ...form, burst })}
          />
        </div>
      )}
      <Lines
        label={t.allowIps}
        value={form.allow}
        onChange={(allow) => setForm({ ...form, allow })}
      />
      <Lines
        label={t.denyIps}
        value={form.deny}
        onChange={(deny) => setForm({ ...form, deny })}
      />
      <Toggle
        label={t.headers}
        value={form.headers}
        onChange={(headers) => setForm({ ...form, headers })}
      />
      <Field label={t.csp}>
        <Input
          value={form.csp ?? ""}
          onChange={(e) => setForm({ ...form, csp: e.target.value || null })}
        />
      </Field>
      <Toggle
        label={t.exploits}
        value={form.block_exploits}
        onChange={(block_exploits) => setForm({ ...form, block_exploits })}
      />
      <Toggle
        label={t.xmlrpc}
        value={form.block_xmlrpc}
        onChange={(block_xmlrpc) => setForm({ ...form, block_xmlrpc })}
      />
      <FormFooter>
        <Button
          disabled={save.isPending}
          onClick={() =>
            save.mutate({
              ...form,
              allow: compact(form.allow),
              deny: compact(form.deny),
            })
          }
        >
          {t.save}
        </Button>
      </FormFooter>
      <div className="mt-2 border-t border-gray-alpha-150 pt-6">
        <BlockRules domainId={domainId} />
      </div>
      <div className="mt-2 border-t border-gray-alpha-150 pt-6">
        <RewriteRules domainId={domainId} />
      </div>
      <h3 className="mt-2 border-t border-gray-alpha-150 pt-6 text-base font-medium">
        {t.basic}
      </h3>
      {auth.data && (
        <p className="text-sm text-muted-foreground">
          {auth.data.username}: {auth.data.paths.join(", ")}
        </p>
      )}
      <Lines label={t.paths} value={paths} onChange={setPaths} />
      <Field label={t.username}>
        <Input
          autoComplete="off"
          value={username}
          onChange={(e) => setUsername(e.target.value)}
        />
      </Field>
      <Field label={t.password}>
        <Input
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
      </Field>
      <FormFooter>
        {auth.data && (
          <Button
            variant="outline"
            disabled={authRemove.isPending}
            onClick={() => authRemove.mutate()}
          >
            {t.authRemove}
          </Button>
        )}
        <Button
          variant="outline"
          disabled={authSave.isPending || !username || password.length < 12}
          onClick={() => authSave.mutate()}
        >
          {t.authSave}
        </Button>
      </FormFooter>
      {(save.isError ||
        auth.isError ||
        authSave.isError ||
        authRemove.isError) && (
        <p role="alert" className="text-sm text-error">
          {t.error}
        </p>
      )}
    </div>
  )
}
