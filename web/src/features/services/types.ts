export type ServiceVerb = "start" | "stop" | "restart" | "reload"

export type ServiceView = {
  /** `nginx`, `php8.3-fpm`, `postgresql`, `mariadb`, `postfix`, `dovecot`, `ssh`. */
  name: string
  unit: string
  version: string | null
  /** `active`, `inactive`, `failed`, `activating`, ..., `not_installed` or `unknown` (dev). */
  state: string
  /** When the unit entered its current active state (ISO). */
  since: string | null
  uptime_seconds: number | null
  /** Has a config test (`nginx -t`, `php-fpm -t`). */
  testable: boolean
  /** Verbs allowed for this unit. */
  actions: ServiceVerb[]
}

export type ServicesList = {
  /** System mode: false in development, where nothing is asked or changed. */
  system: boolean
  services: ServiceView[]
}

export type ConfigTest = {
  name: string
  ok: boolean
  output: string
}
