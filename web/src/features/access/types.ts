export type AccessInfo = {
  host: string
  port: number
  user: string
  shell_access: "none" | "sftp" | "ssh"
  active: boolean
  fingerprint: string | null
  keys: { id: number; public_key: string }[]
}
export type AccessChange =
  | { operation: "add_key"; public_key: string }
  | { operation: "remove_key"; key_id: number }
  | { operation: "password"; password: string | null }
