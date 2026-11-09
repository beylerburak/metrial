import { apiRequest } from "@/lib/api-client"
import type { AccessInfo, AccessChange } from "./types"
export const accessKey = (id: number) => ["access", id] as const
export const fetchAccess = (id: number) =>
  apiRequest<AccessInfo>(`/subscriptions/${id}/access`)
export const changeAccess = (id: number, body: AccessChange) =>
  apiRequest<AccessInfo>(`/subscriptions/${id}/access`, {
    method: "POST",
    body,
  })
