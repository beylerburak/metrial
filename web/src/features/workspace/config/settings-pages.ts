import type { LucideIcon } from "lucide-react"
import {
  ArchiveIcon,
  BanIcon,
  BellRingIcon,
  CircleArrowUpIcon,
  CloudIcon,
  DatabaseIcon,
  DownloadCloudIcon,
  FlameIcon,
  GlobeLockIcon,
  HammerIcon,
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

export type SettingsPageKey =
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

/**
 * Tools & Settings sections for the ⌘K "Pages" group (admins only), in the hub's order. Mirrors
 * `hubGroups` in features/settings/config/hub.ts, which that feature does not export.
 */
export const settingsPages: {
  key: SettingsPageKey
  path: string
  icon: LucideIcon
}[] = [
  { key: "serverSetup", path: "/settings/setup", icon: ListChecksIcon },
  { key: "general", path: "/settings/general", icon: SlidersHorizontalIcon },
  { key: "email", path: "/settings/email", icon: SendIcon },
  { key: "notifications", path: "/settings/notifications", icon: BellRingIcon },
  { key: "team", path: "/settings/team", icon: UsersIcon },
  { key: "tokens", path: "/settings/tokens", icon: KeyRoundIcon },
  {
    key: "databaseServers",
    path: "/settings/database-servers",
    icon: DatabaseIcon,
  },
  { key: "mailServer", path: "/settings/mail", icon: MailIcon },
  { key: "dnsProviders", path: "/settings/dns-providers", icon: GlobeLockIcon },
  { key: "cloudflare", path: "/settings/cloudflare", icon: CloudIcon },
  { key: "backups", path: "/settings/backups", icon: ArchiveIcon },
  { key: "builds", path: "/settings/builds", icon: HammerIcon },
  { key: "importPlesk", path: "/settings/import", icon: DownloadCloudIcon },
  { key: "security", path: "/settings/security", icon: ShieldCheckIcon },
  { key: "firewall", path: "/settings/firewall", icon: FlameIcon },
  { key: "ipBans", path: "/settings/ip-bans", icon: BanIcon },
  { key: "services", path: "/settings/services", icon: ServerCogIcon },
  { key: "updates", path: "/settings/updates", icon: CircleArrowUpIcon },
  { key: "diagnostics", path: "/settings/diagnostics", icon: StethoscopeIcon },
  { key: "logs", path: "/settings/logs", icon: ScrollTextIcon },
  { key: "activity", path: "/settings/activity", icon: HistoryIcon },
]
