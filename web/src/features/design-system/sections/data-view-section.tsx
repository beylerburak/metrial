import type { UseQueryResult } from "@tanstack/react-query"
import {
  CopyIcon,
  GlobeIcon,
  LayoutDashboardIcon,
  PencilIcon,
  PlusIcon,
  ServerIcon,
  Trash2Icon,
  UsersIcon,
} from "lucide-react"
import { Link } from "react-router"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"

import { GallerySection } from "./gallery-section"

type Site = {
  id: number
  domain: string
  owner: string
  plan: string
  status: "active" | "suspended" | "expired"
  created: string
  user: string
}

const DAY = 86400_000
const ago = (days: number) => new Date(Date.now() - days * DAY).toISOString()

const sites: Site[] = [
  {
    id: 1,
    domain: "shop.example.com",
    owner: "Ayşe Yılmaz",
    plan: "Business",
    status: "active",
    created: ago(0.3),
    user: "m12",
  },
  {
    id: 2,
    domain: "blog.example.org",
    owner: "Can Demir",
    plan: "Starter",
    status: "active",
    created: ago(3),
    user: "m13",
  },
  {
    id: 3,
    domain: "studio.example.net",
    owner: "Ayşe Yılmaz",
    plan: "Starter",
    status: "suspended",
    created: ago(12),
    user: "m14",
  },
  {
    id: 4,
    domain: "docs.example.dev",
    owner: "Elif Kaya",
    plan: "Business",
    status: "active",
    created: ago(40),
    user: "m15",
  },
  {
    id: 5,
    domain: "old-site.example.com",
    owner: "Can Demir",
    plan: "Starter",
    status: "expired",
    created: ago(120),
    user: "m16",
  },
]

const STATUS_VARIANT = {
  active: "success",
  suspended: "warning",
  expired: "destructive",
} as const

const columns: DataViewColumn<Site>[] = [
  {
    id: "domain",
    header: "Domain",
    width: "minmax(12rem,2fr)",
    hideable: false,
    cell: (s) => (
      <PrimaryCell
        icon={GlobeIcon}
        title={s.domain}
        subtitle={`${s.owner} · ${s.plan}`}
      />
    ),
    sortValue: (s) => s.domain,
  },
  {
    id: "status",
    header: "Status",
    width: "max-content",
    cell: (s) => (
      <Badge size="sm" variant={STATUS_VARIANT[s.status]}>
        {s.status}
      </Badge>
    ),
    sortValue: (s) => s.status,
  },
  {
    id: "user",
    header: "System user",
    width: "max-content",
    hideBelow: "lg",
    cell: (s) => <MutedCell mono>{s.user}</MutedCell>,
  },
  {
    id: "created",
    header: "Created",
    width: "max-content",
    align: "right",
    hideBelow: "md",
    cell: (s) => <DateCell value={s.created} relative />,
    sortValue: (s) => s.created,
  },
]

const filters: DataViewFilter<Site>[] = [
  {
    id: "status",
    label: "Status",
    pinned: true,
    options: ["active", "suspended", "expired"].map((value) => ({
      value,
      label: value,
    })),
    value: (s) => s.status,
  },
  {
    id: "plan",
    label: "Plan",
    pinned: true,
    options: (rows) => optionsFrom(rows, (s) => s.plan),
    value: (s) => s.plan,
  },
  { id: "created", label: "Created", kind: "date", value: (s) => s.created },
]

const common = {
  columns,
  getRowId: (s: Site) => s.id,
  search: (s: Site) => `${s.domain} ${s.owner} ${s.plan}`,
  searchPlaceholder: "Search sites...",
}

function Note({ children }: { children: React.ReactNode }) {
  return <p className="text-sm text-secondary">{children}</p>
}

/** The shared DataView engine: full list, loading, empty states and the tabs it sits under. */
export function DataViewSection() {
  return (
    <GallerySection id="data-view" title="DataView (every list)">
      <div id="ds-data-view" className="stack gap-2">
        <Note>
          Full list: two-line primary cell, status badge, relative dates,
          search, pinned select filters, a date filter (add it from
          &quot;Filters&quot;), sortable headers, &quot;Customize table&quot;,
          row selection with bulk actions, hover quick action and a row menu.
          Search, sort and filters live in the URL (<code>dv.*</code>).
        </Note>
        <DataView
          {...common}
          id="ds-sites"
          urlPrefix="dv"
          rows={sites}
          filters={filters}
          defaultSort={{ id: "domain", desc: false }}
          rowHref={() => "/design-system#ds-data-view"}
          rowLabel={(s) => s.domain}
          empty={{ icon: <ServerIcon />, title: "No sites yet" }}
          bulkActions={(selected, clear) => (
            <>
              <Button size="xs" variant="outline" onClick={clear}>
                Suspend {selected.length}
              </Button>
              <Button size="xs" variant="outline" onClick={clear}>
                <Trash2Icon />
                Delete
              </Button>
            </>
          )}
          rowActions={(s) => (
            <>
              <RowQuickAction label="Copy domain" icon={CopyIcon} />
              <RowActionsMenu
                label={`Actions for ${s.domain}`}
                actions={[
                  { label: "Edit", icon: PencilIcon, onSelect: () => {} },
                  {
                    label: "Delete",
                    icon: Trash2Icon,
                    destructive: true,
                    onSelect: () => {},
                  },
                ]}
              />
            </>
          )}
        />
      </div>

      <div id="ds-data-view-loading" className="stack gap-2">
        <Note>
          Loading skeleton: pass the page&apos;s <code>query</code>; while it is
          pending the grid header shows with skeleton rows (here a fake pending
          query).
        </Note>
        <DataView
          {...common}
          id="ds-sites-loading"
          query={{ isPending: true } as unknown as UseQueryResult<Site[]>}
          empty={{ icon: <ServerIcon />, title: "No sites yet" }}
        />
      </div>

      <div id="ds-data-view-empty" className="stack gap-2">
        <Note>
          &quot;Nothing yet&quot;: no rows at all (and no search or filter). The
          toolbar hides; the <code>empty</code> prop supplies icon, title,
          description and one primary action.
        </Note>
        <DataView
          {...common}
          id="ds-sites-empty"
          urlPrefix="de"
          rows={[]}
          filters={filters}
          empty={{
            icon: <UsersIcon />,
            title: "No sites yet",
            description: "Create the first site to see it here.",
            action: (
              <Button size="sm">
                <PlusIcon />
                New site
              </Button>
            ),
          }}
        />
      </div>

      <div id="ds-data-view-no-results" className="stack gap-2">
        <Note>
          &quot;No results&quot;: there are rows but the search or filters match
          none. It appears on its own with a &quot;Clear filters&quot; button.
          Try it:{" "}
          <Link
            to="?nr.q=zzzz#ds-data-view-no-results"
            className="underline hover:text-foreground"
          >
            search for &quot;zzzz&quot;
          </Link>
          .
        </Note>
        <DataView
          {...common}
          id="ds-sites-no-results"
          urlPrefix="nr"
          rows={sites}
          filters={filters}
          empty={{ icon: <ServerIcon />, title: "No sites yet" }}
        />
      </div>

      <div id="ds-data-view-tabs" className="stack gap-3">
        <Note>
          Tabs above lists: segmented (<code>muted-pill</code>) and underlined.
          Hover an inactive tab to see the faint pill.
        </Note>
        <Tabs defaultValue="all">
          <TabsList variant="muted-pill">
            <TabsTrigger value="all">All</TabsTrigger>
            <TabsTrigger value="active">Active</TabsTrigger>
            <TabsTrigger value="suspended">Suspended</TabsTrigger>
          </TabsList>
        </Tabs>
        <Tabs defaultValue="overview">
          <TabsList variant="underlined">
            <TabsTrigger value="overview">
              <LayoutDashboardIcon strokeWidth={1.5} />
              Overview
            </TabsTrigger>
            <TabsTrigger value="domains">
              <GlobeIcon strokeWidth={1.5} />
              Domains
            </TabsTrigger>
          </TabsList>
        </Tabs>
      </div>
    </GallerySection>
  )
}
