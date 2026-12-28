export type SettingGroup =
  "general" | "acme" | "smtp" | "mail" | "backups" | "builds"

export type SettingKind =
  "text" | "url" | "email" | "number" | "select" | "secret"

/** Where the effective value comes from. */
export type SettingSource = "db" | "env" | "default" | "unset"

export type Setting = {
  key: string
  group: SettingGroup
  kind: SettingKind
  /** Effective value; null for secrets and when unset. */
  value: string | null
  source: SettingSource
  /** The environment variable that provides the default, if any. */
  env_var: string | null
  /** Its value (null when not set). */
  env_value: string | null
  default: string | null
  secret: boolean
  is_set: boolean
  options: string[] | null
}

export type SettingsView = {
  settings: Setting[]
}

/** `null` (or "") removes the panel override; omitted keys stay as they are. */
export type SettingsChanges = Record<string, string | null>

export type AddressScope =
  "public" | "private" | "tailscale" | "loopback" | "link_local"

export type NetworkSource = "setting" | "env" | "interface" | "system" | "unset"

export type InterfaceAddress = {
  interface: string
  address: string
  scope: AddressScope
}

/** `GET /api/settings/network`: public addresses and the mail host name. */
export type NetworkView = {
  public: {
    ipv4: string | null
    ipv6: string | null
    ipv4_source: NetworkSource
    ipv6_source: NetworkSource
  }
  interfaces: InterfaceAddress[]
  /** Only LAN/Tailscale addresses are known: DNS suggestions need the public one. */
  only_private: boolean
  mail_hostname: {
    value: string | null
    source: NetworkSource
    /** A configured name that is not fully qualified (e.g. `server1`). */
    rejected: string | null
    resolves_to: string[]
    points_here: boolean
  }
}
