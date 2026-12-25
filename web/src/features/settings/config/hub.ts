import type { LucideIcon } from "lucide-react"
import {
  ArchiveIcon,
  BanIcon,
  BellRingIcon,
  CircleArrowUpIcon,
  CloudIcon,
  DatabaseIcon,
  FlameIcon,
  GlobeLockIcon,
  HammerIcon,
  DownloadCloudIcon,
  HistoryIcon,
  KeyRoundIcon,
  ListChecksIcon,
  MailIcon,
  ScrollTextIcon,
  SendIcon,
  ServerCogIcon,
  ShieldCheckIcon,
  SlidersHorizontalIcon,
  StethoscopeIcon,
  UsersIcon,
} from "lucide-react"

export type HubGroupKey =
  "panel" | "hosting" | "migration" | "security" | "system"

export type HubEntryKey =
  | "serverSetup"
  | "general"
  | "email"
  | "notifications"
  | "team"
  | "tokens"
  | "databaseServers"
  | "mailServer"
  | "dnsProviders"
  | "cloudflare"
  | "backups"
  | "builds"
  | "importPlesk"
  | "security"
  | "firewall"
  | "ipBans"
  | "services"
  | "updates"
  | "diagnostics"
  | "logs"
  | "activity"

export type HubEntry = {
  key: HubEntryKey
  /** App path without locale prefix. */
  path: string
  icon: LucideIcon
}

/** The Tools & Settings table of docs/ui.md ("Information architecture"). */
export const hubGroups: { key: HubGroupKey; entries: HubEntry[] }[] = [
  {
    key: "panel",
    entries: [
      { key: "serverSetup", path: "/settings/setup", icon: ListChecksIcon },
      {
        key: "general",
        path: "/settings/general",
        icon: SlidersHorizontalIcon,
      },
      { key: "email", path: "/settings/email", icon: SendIcon },
      {
        key: "notifications",
        path: "/settings/notifications",
        icon: BellRingIcon,
      },
      { key: "team", path: "/settings/team", icon: UsersIcon },
      { key: "tokens", path: "/settings/tokens", icon: KeyRoundIcon },
    ],
  },
  {
    key: "hosting",
    entries: [
      {
        key: "databaseServers",
        path: "/settings/database-servers",
        icon: DatabaseIcon,
      },
      { key: "mailServer", path: "/settings/mail", icon: MailIcon },
      {
        key: "dnsProviders",
        path: "/settings/dns-providers",
        icon: GlobeLockIcon,
      },
      { key: "cloudflare", path: "/settings/cloudflare", icon: CloudIcon },
      { key: "backups", path: "/settings/backups", icon: ArchiveIcon },
      { key: "builds", path: "/settings/builds", icon: HammerIcon },
    ],
  },
  {
    key: "migration",
    entries: [
      {
        key: "importPlesk",
        path: "/settings/import",
        icon: DownloadCloudIcon,
      },
    ],
  },
  {
    key: "security",
    entries: [
      { key: "security", path: "/settings/security", icon: ShieldCheckIcon },
      { key: "firewall", path: "/settings/firewall", icon: FlameIcon },
      { key: "ipBans", path: "/settings/ip-bans", icon: BanIcon },
    ],
  },
  {
    key: "system",
    entries: [
      { key: "services", path: "/settings/services", icon: ServerCogIcon },
      { key: "updates", path: "/settings/updates", icon: CircleArrowUpIcon },
      {
        key: "diagnostics",
        path: "/settings/diagnostics",
        icon: StethoscopeIcon,
      },
      { key: "logs", path: "/settings/logs", icon: ScrollTextIcon },
      { key: "activity", path: "/settings/activity", icon: HistoryIcon },
    ],
  },
]
