import {
  CalendarClockIcon,
  CirclePauseIcon,
  ClockIcon,
  CornerUpRightIcon,
  EllipsisIcon,
  GlobeIcon,
  HardDriveIcon,
  InboxIcon,
  Link2Icon,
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
  type FlowEdge,
  type FlowNode,
  type FlowTone,
} from "@/components/shared/flow-map"
import {
  formatMemory,
  stateKey,
  stateTone,
  type appsMessages,
} from "@/features/apps"

import type { siteMapMessages } from "../messages"
import type { MapNode, SiteMap } from "../types"

type T = (typeof siteMapMessages)["en"]
type AppsT = (typeof appsMessages)["en"]
type Footer = NonNullable<FlowNode["footer"]>
type Status = NonNullable<FlowNode["status"]>

const ICON = { className: "size-[18px] text-secondary", strokeWidth: 1.5 }
const MAX_FOOTER = 3

export type ToFlowOptions = {
  t: T
  apps: AppsT
  /** Builds the click handler of a node (omit for a read-only map). */
  select?: (node: MapNode) => (() => void) | undefined
}

const lucide = (Icon: LucideIcon) => <Icon {...ICON} />

function capFooter(rows: Footer, t: T): Footer {
  if (rows.length <= MAX_FOOTER) return rows
  return [
    ...rows.slice(0, MAX_FOOTER - 1),
    { icon: EllipsisIcon, label: t.more(rows.length - (MAX_FOOTER - 1)) },
  ]
}

function serviceFooter(
  footer: Footer,
  node: MapNode,
  t: T
): Footer | undefined {
  const rows = [
    ...footer,
    ...node.volumes.map((v) => ({ icon: HardDriveIcon, label: v })),
  ]
  return rows.length ? capFooter(rows, t) : undefined
}

function certStatus(node: MapNode, t: T): { status: Status; muted?: boolean } {
  if (node.suspended) {
    return {
      status: { tone: "warning", icon: CirclePauseIcon, label: t.suspended },
      muted: true,
    }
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

function liveStatus(
  node: MapNode,
  t: T,
  apps: AppsT
): { status: Status; muted?: boolean; meta?: string } {
  const memory = (() => {
    const bytes = node.status?.memory_bytes
    const limit = node.memory_mb
    if (bytes != null && limit != null) {
      return `${Math.round(bytes / (1024 * 1024))} / ${limit} MB`
    }
    if (bytes != null) return formatMemory(bytes)
    if (limit != null) return t.memoryLimit(limit)
    return undefined
  })()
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

function hostOf(url: string): string {
  try {
    return new URL(url).host || url
  } catch {
    return url
  }
}

/** The image's own name and tag (`ghcr.io/umami-software/umami:v2` → `umami:v2`). */
function shortImage(image: string): string {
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

function toNode(
  node: MapNode,
  map: SiteMap,
  footer: Footer,
  incomingUses: number,
  { t, apps, select }: ToFlowOptions
): FlowNode {
  const base = {
    id: node.id,
    title: node.name,
    footer: footer.length ? capFooter(footer, t) : undefined,
    onSelect: select?.(node),
  }
  switch (node.kind) {
    case "domain": {
      const cert = certStatus(node, t)
      const logo = node.runtime === "php" || node.runtime === "static"
      return {
        ...base,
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
        ...base,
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
        ...base,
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
        ...base,
        icon: <TechLogo tech={node.tech ?? "docker"} />,
        subtitle: node.image ? shortImage(node.image) : t.build,
        status: live.status,
        muted: live.muted,
        meta: live.meta,
        footer: serviceFooter(footer, node, t),
      }
    }
    case "database":
      return {
        ...base,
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
        ...base,
        title: t.mail,
        icon: lucide(MailIcon),
        subtitle: domain?.name ?? node.name,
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
        ...base,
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

/** SiteMap -> cards and lines: aliases and internal redirects fold into their target. */
export function toFlow(
  map: SiteMap,
  options: ToFlowOptions
): { nodes: FlowNode[]; edges: FlowEdge[] } {
  const { t } = options
  const byId = new Map(map.nodes.map((n) => [n.id, n]))
  const dropped = new Set<string>()
  const footers = new Map<string, Footer>()
  const addFooter = (id: string, row: Footer[number]) =>
    footers.set(id, [...(footers.get(id) ?? []), row])

  for (const e of map.edges) {
    const source = byId.get(e.from)
    if (!source || !byId.has(e.to)) continue
    if (e.kind === "alias") {
      dropped.add(e.from)
      addFooter(e.to, { icon: Link2Icon, label: source.name })
    } else if (e.kind === "redirect") {
      dropped.add(e.from)
      const code = source.redirect?.code
      addFooter(e.to, {
        icon: CornerUpRightIcon,
        label: code ? `${source.name} · ${code}` : source.name,
      })
    }
  }

  const kept = map.edges.filter(
    (e) =>
      e.kind !== "alias" &&
      e.kind !== "redirect" &&
      !dropped.has(e.from) &&
      !dropped.has(e.to)
  )
  const incoming = new Set(kept.map((e) => e.to))
  const uses = new Map<string, number>()
  for (const e of kept) {
    if (e.kind === "uses") uses.set(e.to, (uses.get(e.to) ?? 0) + 1)
  }

  const edges: FlowEdge[] = kept.map((e) => {
    if (e.kind === "route") {
      return {
        from: e.from,
        to: e.to,
        variant: "solid",
        label: e.path && e.path !== "/" ? e.path : undefined,
      }
    }
    if (e.kind === "uses") {
      return {
        from: e.from,
        to: e.to,
        variant: "dashed",
        title: e.via.length ? t.uses(e.via.join(", ")) : undefined,
      }
    }
    return { from: e.from, to: e.to, variant: "dotted" }
  })

  const nodes = map.nodes
    .filter((n) => !dropped.has(n.id))
    .map((n) => {
      if ((n.kind === "app" || n.kind === "process") && !incoming.has(n.id)) {
        const site = `domain:${n.ref_id}`
        if (byId.has(site) && !dropped.has(site)) {
          edges.push({ from: site, to: n.id, variant: "dotted" })
        }
      }
      return toNode(
        n,
        map,
        footers.get(n.id) ?? [],
        uses.get(n.id) ?? 0,
        options
      )
    })
  return { nodes, edges }
}
