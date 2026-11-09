export type ChannelKind = "email" | "webhook" | "telegram"

export type NotificationChannel = {
  id: number
  name: string
  kind: ChannelKind
  enabled: boolean
  created_at: string
  /** Email recipients, comma separated. */
  to: string | null
  /** Webhook URL. */
  url: string | null
  chat_id: string | null
  /** A webhook secret or bot token is stored (never returned). */
  has_secret: boolean
  last_delivered_at: string | null
  /** Most recent failed delivery not followed by a success. */
  last_error: string | null
}

export type NewChannel = {
  name: string
  kind: ChannelKind
  to?: string
  url?: string
  secret?: string
  chat_id?: string
  bot_token?: string
  enabled?: boolean
}

/** Only the fields that change; an empty `secret` removes the webhook secret. */
export type ChannelChanges = {
  name?: string
  enabled?: boolean
  to?: string
  url?: string
  secret?: string
  chat_id?: string
  bot_token?: string
}
