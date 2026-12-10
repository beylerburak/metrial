import { useState } from "react"
import {
  CornerUpRightIcon,
  DatabaseIcon,
  HardDriveIcon,
  LockIcon,
  MailIcon,
  TimerIcon,
} from "lucide-react"

import {
  FlowMap,
  TechLogo,
  type FlowEdge,
  type FlowNode,
} from "@/components/shared/flow-map"

import { GallerySection } from "./gallery-section"

const lucide = "size-[18px] text-secondary"

const baseNodes: FlowNode[] = [
  {
    id: "d-shop",
    title: "shop.example.com",
    subtitle: "WordPress",
    icon: <TechLogo tech="wordpress" />,
    status: { tone: "success", label: "Active", icon: LockIcon },
    meta: "HTTPS",
    rank: "top",
  },
  {
    id: "d-api",
    title: "api.example.com",
    subtitle: "Node.js",
    icon: <TechLogo tech="node" />,
    status: { tone: "success", label: "Active", icon: LockIcon },
    meta: "HTTPS",
    rank: "top",
  },
  {
    id: "d-old",
    title: "old-shop.example.com",
    subtitle: "Redirect to shop.example.com",
    icon: <CornerUpRightIcon className={lucide} strokeWidth={1.5} />,
    status: { tone: "info", label: "Redirect" },
    meta: "301",
    rank: "top",
  },
  {
    id: "p-web",
    title: "web",
    subtitle: "npm run start",
    icon: <TechLogo tech="node" />,
    status: { tone: "success", label: "Running" },
    meta: "312 MB",
  },
  {
    id: "p-worker",
    title: "worker",
    subtitle: "npm run worker",
    icon: <TechLogo tech="node" />,
    status: { tone: "warning", label: "Starting" },
    meta: "48 MB",
  },
  {
    id: "s-umami",
    title: "umami",
    subtitle: "Stack service",
    icon: <TechLogo tech="docker" />,
    status: { tone: "danger", label: "Failed" },
    meta: "Exited (1)",
  },
  {
    id: "s-umami-db",
    title: "umami-db",
    subtitle: "postgres:16",
    icon: <TechLogo tech="postgres" />,
    status: { tone: "neutral", label: "Stopped" },
    footer: [{ icon: HardDriveIcon, label: "umami-db-data" }],
    muted: true,
  },
  {
    id: "db-shop",
    title: "m12_shop",
    subtitle: "MariaDB",
    icon: <TechLogo tech="mariadb" />,
    status: { tone: "success", label: "Online" },
    meta: "184 MB",
    metaIcon: DatabaseIcon,
    rank: "bottom",
  },
  {
    id: "db-api",
    title: "m12_api",
    subtitle: "PostgreSQL",
    icon: <TechLogo tech="postgres" />,
    status: { tone: "success", label: "Online" },
    meta: "62 MB",
    metaIcon: DatabaseIcon,
    rank: "bottom",
  },
  {
    id: "mail",
    title: "example.com",
    subtitle: "Mail",
    icon: <MailIcon className={lucide} strokeWidth={1.5} />,
    status: { tone: "success", label: "Active" },
    meta: "4 mailboxes",
    rank: "bottom",
  },
  {
    id: "cron",
    title: "Cron",
    subtitle: "Scheduled tasks",
    icon: <TimerIcon className={lucide} strokeWidth={1.5} />,
    status: { tone: "success", label: "Enabled" },
    meta: "3 jobs",
  },
]

const edges: FlowEdge[] = [
  {
    from: "d-shop",
    to: "db-shop",
    variant: "solid",
    title: "Serves shop.example.com",
  },
  { from: "d-api", to: "p-web", variant: "solid", label: "/api/" },
  { from: "d-api", to: "p-worker", variant: "solid", label: "/jobs/" },
  { from: "d-shop", to: "s-umami", variant: "solid", label: "/stats/" },
  { from: "d-old", to: "d-shop", variant: "dashed", label: "301" },
  { from: "p-web", to: "db-api", variant: "dashed", title: "Uses m12_api" },
  { from: "p-worker", to: "db-api", variant: "dashed" },
  {
    from: "s-umami",
    to: "s-umami-db",
    variant: "dotted",
    title: "Depends on umami-db",
  },
  {
    from: "d-shop",
    to: "mail",
    variant: "dashed",
    title: "Sends mail for example.com",
  },
]

export function FlowMapSection() {
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const nodes = baseNodes.map((node) => ({
    ...node,
    onSelect: () => setSelectedId(node.id),
  }))
  const selected = baseNodes.find((n) => n.id === selectedId)

  return (
    <GallerySection id="flow-map" title="Flow map">
      <FlowMap
        nodes={nodes}
        edges={edges}
        ariaLabel="How the subscription is wired"
        expandLabel="Expand"
        fullscreenTitle="Subscription map"
        fullscreenSubtitle="Click a card to see its details"
        selectedId={selectedId}
        onPaneClick={() => setSelectedId(null)}
        fullscreenAside={
          selected && (
            <div className="p-6">
              <div className="text-lg font-medium">{selected.title}</div>
              {selected.subtitle && (
                <div className="mt-1 text-sm text-secondary">
                  {selected.subtitle}
                </div>
              )}
            </div>
          )
        }
      />
    </GallerySection>
  )
}
