import type { ReactNode } from "react"
import {
  CalendarClockIcon,
  CirclePauseIcon,
  ClockIcon,
  CornerUpRightIcon,
  GlobeIcon,
  InboxIcon,
  LinkIcon,
  LockIcon,
  LockOpenIcon,
  MailIcon,
  ShieldAlertIcon,
  UnlinkIcon,
  type LucideIcon,
} from "lucide-react"

import {
  TechLogo,
  type FlowNode,
  type FlowTone,
} from "@/components/shared/flow-map"
import {
  formatMemory,
  stateKey,
  stateTone,
  type appsMessages,
} from "@/features/apps"
import { hasAddress, siteName } from "@/lib/project-name"

import type { siteMapMessages } from "../messages"
import type { MapNode, SiteMap } from "../types"

export type T = (typeof siteMapMessages)["en"]
export type AppsT = (typeof appsMessages)["en"]
export type Status = NonNullable<FlowNode["status"]>

const ICON = { className: "size-[18px] text-secondary", strokeWidth: 1.5 }

const lucide = (Icon: LucideIcon) => <Icon {...ICON} />

/** What a card (and the inspector's header) says about a node. */
export type NodeInfo = {
  title: string
  subtitle?: string
  icon: ReactNode
  status: Status
  muted?: boolean
  /** Right side of the status row (memory). */
  meta?: string
  rank?: "top" | "bottom"
}

function certStatus(node: MapNode, t: T): { status: Status; muted?: boolean } {
  if (node.suspended) {
    return {
      status: { tone: "warning", icon: CirclePauseIcon, label: t.suspended },
      muted: true,
    }
  }
  if (!hasAddress(node.name)) {
    return { status: { tone: "neutral", icon: UnlinkIcon, label: t.noDomain } }
  }
  switch (node.https) {
    case "letsencrypt":
    case "custom":
      return { status: { tone: "success", icon: LockIcon, label: t.https } }
    case "selfsigned":
      return {
        status: { tone: "warning", icon: ShieldAlertIcon, label: t.selfSigned },
      }
    default:
      return {
        status: { tone: "neutral", icon: LockOpenIcon, label: t.noCertificate },
      }
  }
}

/** Live memory against the limit: `312 / 512 MB`, `312 MB` or `512 MB limit`. */
export function memoryText(node: MapNode, t: T): string | undefined {
  const bytes = node.status?.memory_bytes
  const limit = node.memory_mb
  if (bytes != null && limit != null) {
    return `${Math.round(bytes / (1024 * 1024))} / ${limit} MB`
  }
  if (bytes != null) return formatMemory(bytes)
  if (limit != null) return t.memoryLimit(limit)
  return undefined
}

function liveStatus(
  node: MapNode,
  t: T,
  apps: AppsT
): { status: Status; muted?: boolean; meta?: string } {
  const memory = memoryText(node, t)
  if (node.status) {
    const tone = stateTone(node.status)
    return {
      status: {
        tone: (tone === "info" ? "warning" : tone) as FlowTone,
        label: apps.states[stateKey(node.status)] ?? node.status.state,
      },
      muted: node.suspended || undefined,
      meta: memory,
    }
  }
  if (node.suspended) {
    return {
      status: { tone: "neutral", label: t.stopped },
      muted: true,
      meta: memory,
    }
  }
  return {
    status: { tone: "neutral", label: apps.states.installed },
    meta: memory,
  }
}

export function hostOf(url: string): string {
  try {
    return new URL(url).host || url
  } catch {
    return url
  }
}

/** The image's own name and tag (`ghcr.io/umami-software/umami:v2` → `umami:v2`). */
export function shortImage(image: string): string {
  return image.split("@")[0].split("/").pop() ?? image
}

function domainSubtitle(node: MapNode, t: T): string {
  switch (node.runtime) {
    case "php": {
      const base = node.tech === "wordpress" ? t.wordpress : t.php
      const php = node.version ? `PHP ${node.version}` : "PHP"
      return node.tech === "wordpress" ? `${base} · ${php}` : php
    }
    case "static":
      return t.staticFiles
    case "node":
      return t.nodeApp
    case "stack":
      return t.stack(node.stack?.name ?? "")
    default:
      return t.container
  }
}

/**
 * Title, subtitle, icon and status of a node: the one place a card and the inspector read
 * from. `incomingUses` is how many cards use it (a database's status line).
 */
export function describeNode(
  node: MapNode,
  map: SiteMap,
  incomingUses: number,
  { t, apps }: { t: T; apps: AppsT }
): NodeInfo {
  switch (node.kind) {
    case "domain": {
      const cert = certStatus(node, t)
      const logo = node.runtime === "php" || node.runtime === "static"
      return {
        title: siteName(node.name),
        icon: logo ? (
          <TechLogo
            tech={node.tech ?? (node.runtime === "php" ? "php" : "static")}
          />
        ) : (
          lucide(GlobeIcon)
        ),
        subtitle: domainSubtitle(node, t),
        status: cert.status,
        muted: cert.muted,
        rank: "top",
      }
    }
    case "redirect": {
      const cert = certStatus(node, t)
      return {
        title: node.name,
        icon: lucide(CornerUpRightIcon),
        subtitle: node.redirect
          ? `${node.redirect.code} → ${hostOf(node.redirect.url)}`
          : undefined,
        status: cert.status,
        muted: cert.muted,
        rank: "top",
      }
    }
    case "app":
    case "process": {
      const live = liveStatus(node, t, apps)
      const port = node.ports[0]
      return {
        title: node.name,
        icon: <TechLogo tech={node.tech ?? "node"} />,
        subtitle:
          node.runtime === "container"
            ? node.image
              ? shortImage(node.image)
              : t.container
            : port != null
              ? t.nodePort(port)
              : t.nodeBackground,
        status: live.status,
        muted: live.muted,
        meta: live.meta,
      }
    }
    case "service": {
      const live = liveStatus(node, t, apps)
      return {
        title: node.name,
        icon: <TechLogo tech={node.tech ?? "docker"} />,
        subtitle: node.image ? shortImage(node.image) : t.build,
        status: live.status,
        muted: live.muted,
        meta: live.meta,
      }
    }
    case "database":
      return {
        title: node.name,
        icon: <TechLogo tech={node.tech ?? "mariadb"} />,
        subtitle: node.tech === "postgres" ? "PostgreSQL" : "MariaDB",
        status:
          incomingUses > 0
            ? { tone: "neutral", icon: LinkIcon, label: t.usedBy(incomingUses) }
            : { tone: "warning", icon: UnlinkIcon, label: t.notUsed },
        rank: "bottom",
      }
    case "mail": {
      const domain = map.nodes.find((n) => n.id === `domain:${node.ref_id}`)
      return {
        title: t.mail,
        icon: lucide(MailIcon),
        subtitle: siteName(domain?.name ?? node.name),
        status: {
          tone: "neutral",
          icon: InboxIcon,
          label: t.mailboxes(node.count ?? 0),
        },
        rank: "bottom",
      }
    }
    case "cron":
      return {
        title: t.cron,
        icon: lucide(ClockIcon),
        subtitle: t.scheduled,
        status: {
          tone: "neutral",
          icon: CalendarClockIcon,
          label: t.jobs(node.count ?? 0),
        },
      }
  }
}
