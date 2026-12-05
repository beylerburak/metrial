import { apiRequest } from "@/lib/api-client"

import type {
  DbUiHostResult,
  EchoResult,
  PanelHostResult,
  PublicIpChange,
  SetupStatus,
  SmtpProbe,
  StepKey,
} from "./types"

export const setupQueryKey = ["setup"] as const

export function fetchSetup(): Promise<SetupStatus> {
  return apiRequest<SetupStatus>("/setup")
}

const post = <T>(path: string, body?: unknown) =>
  apiRequest<T>(`/setup${path}`, { method: "POST", body })

export const setPublicIp = (change: PublicIpChange) =>
  post<SetupStatus>("/public-ip", change)

/** Calls the external IP echo service: only on an explicit click. */
export const detectIp = () => post<EchoResult>("/detect-ip")

export const setPanelHost = (body: { host: string; tls: boolean }) =>
  post<PanelHostResult>("/panel-host", body)

/** `host: null` puts phpMyAdmin and pgweb back on the panel's own origin. */
export const setDbUiHost = (body: { host: string | null; tls: boolean }) =>
  post<DbUiHostResult>("/db-ui-host", body)

export const setMailHost = (name: string) =>
  post<SetupStatus>("/mail-host", { name })

export const setAcmeEmail = (email: string) =>
  post<SetupStatus>("/acme-email", { email })

/** Connects to port 25 of a public MX: only on an explicit click. */
export const smtpCheck = () => post<SmtpProbe>("/smtp-check")

export const createDefaultPlan = (name: string) =>
  post<{ id: number; name: string }>("/default-plan", { name })

export const skipStep = (body: { step: StepKey; skipped: boolean }) =>
  post<SetupStatus>("/skip", body)

export const dismissSetup = () => post<SetupStatus>("/dismiss")
export const completeSetup = () => post<SetupStatus>("/complete")
export const reopenSetup = () => post<SetupStatus>("/reopen")
