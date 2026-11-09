import { useState } from "react"
import { BanIcon, LockOpenIcon, PlusIcon } from "lucide-react"
import { toast } from "sonner"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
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
import { FormDialog } from "@/components/shared/form-dialog"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { useMessages } from "@/i18n"
import { securityMessages } from "../messages"
import { addBan, removeBan, configureBans } from "../api"
import { useSecurityMutation } from "../hooks/use-security-mutation"
import type { BanView, BruteForce } from "../types"
import { Field, NumberField, Lines, compact } from "./fields"

type Ban = BanView["bans"][number]

/** Brute-force protection settings: one row per setting, each saved on its own. */
export function BansForm({ view }: { view: BanView }) {
  const t = useMessages(securityMessages)
  const s = view.settings
  const [dialog, setDialog] = useState<"limits" | "allow" | null>(null)
  const [limits, setLimits] = useState(s)
  const [allow, setAllow] = useState(s.allowlist)
  const configure = useSecurityMutation(configureBans)
  const save = (next: BruteForce, onDone?: () => void) =>
    configure.mutate(next, {
      onSuccess: () => {
        toast.success(t.savedToast)
        onDone?.()
      },
    })
  return (
    <section className="flex flex-col gap-3">
      <SettingsRows>
        <SettingsRow
          title={t.enabled}
          description={t.banEnabledDescription}
          action={
            <Switch
              aria-label={t.enabled}
              checked={s.enabled}
              disabled={configure.isPending}
              onCheckedChange={(enabled) => save({ ...s, enabled })}
            />
          }
        />
        <SettingsRow
          title={t.limits}
          description={t.limitsValue(
            s.threshold,
            s.window_seconds,
            s.ban_seconds
          )}
          action={
            <Button
              variant="outline"
              onClick={() => {
                setLimits(s)
                setDialog("limits")
              }}
            >
              {t.change}
            </Button>
          }
        />
        <SettingsRow
          title={t.allowlistTitle}
          description={
            s.allowlist.length > 0 ? (
              <span className="tabular-nums">{s.allowlist.join(", ")}</span>
            ) : (
              t.allowlistEmpty
            )
          }
          action={
            <Button
              variant="outline"
              onClick={() => {
                setAllow(s.allowlist)
                setDialog("allow")
              }}
            >
              {t.change}
            </Button>
          }
        />
      </SettingsRows>
      {configure.isError && (
        <p role="alert" className="text-sm text-error">
          {t.error}
        </p>
      )}
      <FormDialog
        open={dialog === "limits"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={t.limits}
        submitLabel={t.save}
        isPending={configure.isPending}
        disabled={
          limits.threshold < 1 ||
          limits.window_seconds < 1 ||
          limits.ban_seconds < 1
        }
        onSubmit={() => save(limits, () => setDialog(null))}
      >
        {(
          [
            ["threshold", t.threshold],
            ["window_seconds", t.window],
            ["ban_seconds", t.duration],
          ] as const
        ).map(([key, label]) => (
          <NumberField
            key={key}
            label={label}
            value={limits[key]}
            onChange={(v) => setLimits({ ...limits, [key]: v })}
          />
        ))}
      </FormDialog>
      <FormDialog
        open={dialog === "allow"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={t.allowlistTitle}
        submitLabel={t.save}
        isPending={configure.isPending}
        onSubmit={() =>
          save({ ...s, allowlist: compact(allow) }, () => setDialog(null))
        }
      >
        <Lines label={t.allowlist} value={allow} onChange={setAllow} />
      </FormDialog>
    </section>
  )
}

/** Currently banned addresses plus a manual ban dialog. */
export function ActiveBans({ view }: { view: BanView }) {
  const t = useMessages(securityMessages),
    [ip, setIp] = useState(""),
    [open, setOpen] = useState(false)
  const ban = useSecurityMutation((address: string) =>
      addBan(address, view.settings.ban_seconds)
    ),
    unban = useSecurityMutation(removeBan)
  const columns: DataViewColumn<Ban>[] = [
    {
      id: "ip",
      header: t.ip,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (b) => b.ip,
      cell: (b) => (
        <PrimaryCell icon={BanIcon} title={b.ip} subtitle={b.source} />
      ),
    },
    {
      id: "source",
      header: t.source,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      defaultHidden: true,
      sortValue: (b) => b.source,
      cell: (b) => <MutedCell>{b.source}</MutedCell>,
    },
    {
      id: "expires",
      header: t.expires,
      width: "max-content",
      align: "right",
      sortValue: (b) => b.expires_at,
      cell: (b) => <DateCell value={b.expires_at} />,
    },
  ]
  const filters: DataViewFilter<Ban>[] = [
    {
      id: "source",
      label: t.source,
      pinned: true,
      options: (rows) => optionsFrom(rows, (b) => b.source),
      value: (b) => b.source,
    },
  ]
  return (
    <section className="flex flex-col gap-3">
      <SectionHeader
        title={t.activeBans}
        description={t.activeBansDescription}
        actions={
          <Button
            onClick={() => {
              ban.reset()
              setOpen(true)
            }}
          >
            <PlusIcon />
            {t.ban}
          </Button>
        }
      />
      <DataView
        id="security-bans"
        rows={view.bans}
        columns={columns}
        filters={filters}
        getRowId={(b) => b.ip}
        rowLabel={(b) => b.ip}
        search={(b) => `${b.ip} ${b.source}`}
        searchPlaceholder={t.searchBans}
        defaultSort={{ id: "expires", desc: false }}
        empty={{
          icon: <BanIcon />,
          title: t.empty.title,
          description: t.empty.description,
        }}
        rowActions={(b) => (
          <>
            <RowQuickAction
              label={t.unban}
              icon={LockOpenIcon}
              disabled={unban.isPending}
              onClick={() => unban.mutate(b.ip)}
            />
            <RowActionsMenu
              label={`${t.unban} ${b.ip}`}
              actions={[
                {
                  label: t.unban,
                  icon: LockOpenIcon,
                  disabled: unban.isPending,
                  onSelect: () => unban.mutate(b.ip),
                },
              ]}
            />
          </>
        )}
      />
      {unban.isError && (
        <p role="alert" className="text-sm text-error">
          {t.error}
        </p>
      )}
      <FormDialog
        open={open}
        onOpenChange={setOpen}
        title={t.ban}
        submitLabel={t.ban}
        isPending={ban.isPending}
        disabled={!ip.trim()}
        error={ban.isError ? t.error : null}
        onSubmit={() =>
          ban.mutate(ip.trim(), {
            onSuccess: () => {
              setIp("")
              setOpen(false)
            },
          })
        }
      >
        <Field label={t.ip}>
          <Input value={ip} onChange={(e) => setIp(e.target.value)} />
        </Field>
      </FormDialog>
    </section>
  )
}
