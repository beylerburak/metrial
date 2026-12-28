import { apiRequest } from "@/lib/api-client"
import type {
  Backup,
  BackupContent,
  BackupMode,
  BackupQuota,
  Destination,
  DestinationCreate,
  DestinationTest,
  DestinationUpdate,
  GoogleConnect,
  GoogleStatus,
  PickerToken,
  RecoveryKey,
  Restored,
  RestoreMode,
  Schedule,
  SubscriptionOption,
} from "./types"
import type { Drill, DrillOverview } from "./drill-types"
import type { Plan, PlanInput, ProjectPlanMembership, Run, RunDetail } from "./plan-types"
export const listBackups = (id?: number) =>
  apiRequest<Backup[]>(`/backups${id ? `?subscription_id=${id}` : ""}`)
export const getQuota = (subscriptionId: number) =>
  apiRequest<BackupQuota>(`/projects/${subscriptionId}/backup-quota`)
export const createBackup = (body: {
  subscription_id: number
  destination_id?: number
  mode?: BackupMode
  content?: BackupContent
}) => apiRequest<Backup>("/backups", { method: "POST", body })
export const removeBackup = (v: { id: number; force?: boolean }) =>
  apiRequest<Backup>(`/backups/${v.id}${v.force ? "?force=true" : ""}`, {
    method: "DELETE",
    body: { confirm: true },
  })
export const restoreBackup = (body: {
  id: number
  subscription_id: number
  confirm: string
  path: string | null
  safety_snapshot: boolean
  mode: RestoreMode
  database: string | null
  mailbox: string | null
  clone_domain: string | null
  passwords: Record<string, string>
}) => apiRequest<Restored>("/backups/restore", { method: "POST", body })
export const listDrills = (subscriptionId: number) =>
  apiRequest<Drill[]>(`/projects/${subscriptionId}/backups/drills`)
export const listDrillOverview = () =>
  apiRequest<DrillOverview[]>("/backups/drills")
export const startDrill = (subscriptionId: number) =>
  apiRequest<Drill>(`/projects/${subscriptionId}/backups/drill`, {
    method: "POST",
  })
export const getRecoveryKey = (id: number) =>
  apiRequest<RecoveryKey>(`/backups/${id}/recovery-key`, { method: "POST" })

export const getSchedule = (scope: number) =>
  apiRequest<Schedule>(`/backup-schedules/${scope}`)
export const saveSchedule = (s: Schedule) => {
  // `target` is legacy: the destination replaces it.
  const { target: _target, ...body } = s
  void _target
  return apiRequest<Schedule>(`/backup-schedules/${s.scope}`, {
    method: "PUT",
    body,
  })
}

export const listDestinations = () =>
  apiRequest<Destination[]>("/backup-destinations")
export const createDestination = (body: DestinationCreate) =>
  apiRequest<Destination>("/backup-destinations", { method: "POST", body })
export const updateDestination = (id: number, body: DestinationUpdate) =>
  apiRequest<Destination>(`/backup-destinations/${id}`, {
    method: "PUT",
    body,
  })
export const removeDestination = (id: number) =>
  apiRequest<unknown>(`/backup-destinations/${id}`, {
    method: "DELETE",
    body: { confirm: true },
  })
export const testDestination = (id: number) =>
  apiRequest<DestinationTest>(`/backup-destinations/${id}/test`, {
    method: "POST",
  })
export const getGoogleStatus = () =>
  apiRequest<GoogleStatus>("/backup-destinations/google")
export const connectGoogle = (body: GoogleConnect) =>
  apiRequest<{ url: string }>("/backup-destinations/google/connect", {
    method: "POST",
    body,
  })
export const completeOauth = (state: string) =>
  apiRequest<Destination>("/backup-destinations/oauth/complete", {
    method: "POST",
    body: { state },
  })

/** Short-lived token for the Google Picker (choosing a Drive destination's folder). */
export const getPickerToken = (id: number) =>
  apiRequest<PickerToken>(`/backup-destinations/${id}/picker`, {
    method: "POST",
  })

export const listPlans = () => apiRequest<Plan[]>("/backup-plans")
export const createPlan = (body: PlanInput) =>
  apiRequest<Plan>("/backup-plans", { method: "POST", body })
export const updatePlan = (id: number, body: PlanInput) =>
  apiRequest<Plan>(`/backup-plans/${id}`, { method: "PUT", body })
export const setPlanEnabled = (id: number, enabled: boolean) =>
  apiRequest<Plan>(`/backup-plans/${id}/enabled`, {
    method: "PUT",
    body: { enabled },
  })
export const removePlan = (id: number) =>
  apiRequest<Plan>(`/backup-plans/${id}`, {
    method: "DELETE",
    body: { confirm: true },
  })
export const runPlan = (id: number) =>
  apiRequest<RunDetail>(`/backup-plans/${id}/run`, { method: "POST" })
export const listPlanRuns = (id: number, limit = 30) =>
  apiRequest<Run[]>(`/backup-plans/${id}/runs?limit=${limit}`)
export const getPlanRun = (runId: number) =>
  apiRequest<RunDetail>(`/backup-plan-runs/${runId}`)

/** Just what the pickers need; the full record lives in the subscriptions feature. */
export const listSubscriptionOptions = () =>
  apiRequest<SubscriptionOption[]>("/projects")

export const listProjectPlans = (project: number) =>
  apiRequest<ProjectPlanMembership[]>(`/projects/${project}/backup-plans`)

export const setProjectPlan = (project: number, plan: number, included: boolean) =>
  apiRequest<ProjectPlanMembership>(`/projects/${project}/backup-plans/${plan}`, {
    method: "PUT",
    body: { included },
  })
