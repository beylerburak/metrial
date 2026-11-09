import { apiRequest } from "@/lib/api-client"

import type { CloudflareSettings, CloudflareView } from "./types"

export const getCloudflare = () => apiRequest<CloudflareView>("/cloudflare")
export const setCloudflare = (body: CloudflareSettings) =>
  apiRequest<CloudflareView>("/cloudflare", { method: "PUT", body })
export const refreshCloudflare = () =>
  apiRequest<CloudflareView>("/cloudflare/refresh", { method: "POST" })
