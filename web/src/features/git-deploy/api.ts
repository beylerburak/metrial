import { apiRequest } from "@/lib/api-client"

import type {
  BuildDetection,
  BuildSettings,
  BuildSettingsInput,
  Deployment,
  DeploymentDetail,
  EnvInput,
  SiteGit,
  SiteGitInput,
  SubscriptionEnv,
  SubscriptionEnvResult,
} from "./types"

export const siteGitQueryKey = (domainId: number) =>
  ["site-git", domainId] as const

export const siteDeploymentsQueryKey = (domainId: number) =>
  ["site-deployments", domainId] as const

export const subscriptionGitQueryKey = (subscriptionId: number) =>
  ["subscription-git", subscriptionId] as const

export const subscriptionDeploymentsQueryKey = (subscriptionId: number) =>
  ["subscription-deployments", subscriptionId] as const

export const recentDeploymentsQueryKey = (own: boolean) =>
  ["recent-deployments", own] as const

export const subscriptionEnvQueryKey = (subscriptionId: number) =>
  ["subscription-env", subscriptionId] as const

export const deploymentQueryKey = (id: number) => ["deployment", id] as const

/** Everything a git change can touch (the site, the subscription overview, the histories). */
export const gitQueryKeys = [
  ["site-git"],
  ["site-deployments"],
  ["subscription-git"],
  ["subscription-deployments"],
  ["recent-deployments"],
  // The projects list and the sidebar show the last deployment.
  ["subscriptions"],
] as const

/** The site's repository, or `null` when none is connected. */
export function fetchSiteGit(domainId: number): Promise<SiteGit | null> {
  return apiRequest<SiteGit | null>(`/domains/${domainId}/git`)
}

export function saveSiteGit(
  domainId: number,
  repo: SiteGitInput
): Promise<SiteGit> {
  return apiRequest<SiteGit>(`/domains/${domainId}/git`, {
    method: "PUT",
    body: repo,
  })
}

/** Removes the working copy and the releases; the live files stay. */
export function disconnectSiteGit(
  domainId: number,
  domain: string
): Promise<void> {
  return apiRequest<void>(`/domains/${domainId}/git`, {
    method: "DELETE",
    body: { confirm: domain },
  })
}

export function saveBuildSettings(
  domainId: number,
  settings: BuildSettingsInput
): Promise<BuildSettings> {
  return apiRequest<BuildSettings>(`/domains/${domainId}/git/build`, {
    method: "PUT",
    body: settings,
  })
}

/** Suggests build settings from the site's subdirectory (may clone it shallowly first). */
export function detectBuild(domainId: number): Promise<BuildDetection> {
  return apiRequest<BuildDetection>(`/domains/${domainId}/git/detect`)
}

export function fetchSiteDeployments(domainId: number): Promise<Deployment[]> {
  return apiRequest<Deployment[]>(`/domains/${domainId}/deployments`)
}

export function startDeployment(domainId: number): Promise<Deployment> {
  return apiRequest<Deployment>(`/domains/${domainId}/deployments`, {
    method: "POST",
  })
}

export function fetchDeployment(id: number): Promise<DeploymentDetail> {
  return apiRequest<DeploymentDetail>(`/deployments/${id}`)
}

/** Makes the release of deployment `id` live again (a new deployment of kind `rollback`). */
export function rollbackDeployment(id: number): Promise<Deployment> {
  return apiRequest<Deployment>(`/deployments/${id}/rollback`, {
    method: "POST",
  })
}

export function fetchSubscriptionGit(
  subscriptionId: number
): Promise<SiteGit[]> {
  return apiRequest<SiteGit[]>(`/projects/${subscriptionId}/git`)
}

export function fetchSubscriptionDeployments(
  subscriptionId: number
): Promise<Deployment[]> {
  return apiRequest<Deployment[]>(`/projects/${subscriptionId}/deployments`)
}

/** The latest across every project the user sees; `own`: only those without a customer. */
export function fetchRecentDeployments(own: boolean): Promise<Deployment[]> {
  return apiRequest<Deployment[]>(`/deployments${own ? "?own=1" : ""}`)
}

export function fetchSubscriptionEnv(
  subscriptionId: number
): Promise<SubscriptionEnv> {
  return apiRequest<SubscriptionEnv>(`/projects/${subscriptionId}/env`)
}

export function saveSubscriptionEnv(
  subscriptionId: number,
  env: EnvInput[]
): Promise<SubscriptionEnvResult> {
  return apiRequest<SubscriptionEnvResult>(`/projects/${subscriptionId}/env`, {
    method: "PUT",
    body: { env },
  })
}
