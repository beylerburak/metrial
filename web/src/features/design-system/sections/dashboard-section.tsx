import {
  CircleCheckIcon,
  GlobeIcon,
  LayoutGridIcon,
  OctagonAlertIcon,
  ServerCogIcon,
} from "lucide-react"

import {
  DataView,
  DateCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import {
  CountChip,
  DashboardBackdrop,
  DashboardStat,
  DashboardStatRow,
  DashboardTile,
  DashboardTileFooter,
} from "@/components/shared/dashboard-tile"
import { Step, Steps, StatusBar } from "@/components/shared/get-started"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"

import { GallerySection } from "./gallery-section"

const attention = [
  {
    subject: "shop.example.com",
    type: "Certificate renewal failed",
    at: "2026-11-06T09:30:00Z",
  },
  {
    subject: "blog.example.org",
    type: "Term ends in 3 days",
    at: "2026-11-04T12:00:00Z",
  },
]

const attentionColumns: DataViewColumn<(typeof attention)[number]>[] = [
  {
    id: "type",
    header: "Type",
    width: "minmax(12rem,2fr)",
    hideable: false,
    cell: (a) => (
      <PrimaryCell
        icon={OctagonAlertIcon}
        title={a.type}
        subtitle={a.subject}
      />
    ),
  },
  {
    id: "severity",
    header: "Severity",
    width: "max-content",
    cell: () => (
      <Badge variant="destructive" size="sm">
        Critical
      </Badge>
    ),
  },
  {
    id: "when",
    header: "When",
    width: "max-content",
    align: "right",
    cell: (a) => <DateCell value={a.at} relative />,
  },
]

/** Dashboard tiles, alerts table and get-started steps (Overview page). */
export function DashboardSection() {
  return (
    <GallerySection id="dashboard" title="Dashboard (Analytics, Alerts, Home)">
      <div id="ds-dashboard-tiles">
        <DashboardBackdrop>
          <DashboardTile>
            <DashboardStatRow className="@6xl/main:grid-cols-3">
              <DashboardStat
                label="Active subscriptions"
                value="24"
                hint="2 suspended"
                icon={LayoutGridIcon}
              />
              <DashboardStat
                label="Terms ending soon"
                value="3"
                hint="Within 7 days"
                status={
                  <Badge variant="warning" size="xs">
                    Needs action
                  </Badge>
                }
              />
              <DashboardStat label="Domains" value="41" icon={GlobeIcon} />
            </DashboardStatRow>
          </DashboardTile>
          <DashboardTile title="Server health" value="web-01">
            <p className="text-sm text-secondary">Chart or meters go here.</p>
            <DashboardTileFooter
              icon={ServerCogIcon}
              title="Services"
              description="Collapsible footer row"
              badge={<CountChip>7/7</CountChip>}
              showLabel="Show"
              hideLabel="Hide"
            >
              <p className="text-sm text-secondary">Revealed content.</p>
            </DashboardTileFooter>
          </DashboardTile>
        </DashboardBackdrop>
      </div>
      <div id="ds-boxed-table">
        <DataView
          id="ds-attention"
          rows={attention}
          getRowId={(a) => a.subject}
          rowHref={() => "/design-system#ds-boxed-table"}
          toolbar={false}
          pageSize={0}
          columns={attentionColumns}
          empty={{
            icon: <CircleCheckIcon />,
            title: "All clear",
            description: "Empty state of a toolbar-less DataView.",
          }}
        />
      </div>
      <div id="ds-get-started" className="max-w-2xl">
        <Steps>
          <Step
            done
            title="Create a hosting plan"
            description="A finished step."
          />
          <Step
            title="Add a customer"
            description="An open step with its action."
            action={<Button size="sm">New customer</Button>}
          />
        </Steps>
        <StatusBar
          className="mt-8"
          link={<a href="#ds-get-started">Server health →</a>}
        >
          Server is up · 7 of 7 services running
        </StatusBar>
      </div>
    </GallerySection>
  )
}
