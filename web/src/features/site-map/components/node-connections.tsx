import { SectionHeader } from "@/components/shared/section-card"
import { cn } from "@/lib/utils"

import type { ConnectionGroup, ConnectionRow } from "../lib/connections"
import type { AppsT, T } from "../lib/describe"
import { describeNode } from "../lib/describe"
import type { SiteMap } from "../types"

const ROW_CLASS =
  "flex h-10 w-full items-center gap-2.5 rounded-lg px-2 text-left"

function Row({
  row,
  map,
  t,
  apps,
  onSelect,
}: {
  row: ConnectionRow
  map: SiteMap
  t: T
  apps: AppsT
  onSelect: (id: string) => void
}) {
  const info = describeNode(row.node, map, 0, { t, apps })
  const content = (
    <>
      <span className="grid size-[18px] shrink-0 place-items-center">
        {info.icon}
      </span>
      <span className="min-w-0 shrink truncate text-sm text-foreground">
        {info.title}
      </span>
      {row.detail ? (
        <span className="ml-auto min-w-0 truncate pl-2 text-right text-[13px] text-secondary">
          {row.detail}
        </span>
      ) : null}
    </>
  )
  const targetId = row.targetId
  if (targetId === null) return <li className={ROW_CLASS}>{content}</li>
  return (
    <li>
      <button
        type="button"
        onClick={() => onSelect(targetId)}
        className={cn(ROW_CLASS, "focus-ring hover:bg-gray-alpha-100")}
      >
        {content}
      </button>
    </li>
  )
}

const LABEL: Record<ConnectionGroup["key"], (t: T["inspector"]) => string> = {
  receives: (t) => t.receives,
  uses: (t) => t.usesGroup,
  usedBy: (t) => t.usedByGroup,
  alsoAnswers: (t) => t.alsoAnswers,
  redirectedHere: (t) => t.redirectedHere,
  mail: () => "",
  site: (t) => t.site,
}

/** Who sends traffic to a node, what it uses and what uses it. */
export function NodeConnections({
  groups,
  map,
  t,
  apps,
  onSelect,
}: {
  groups: ConnectionGroup[]
  map: SiteMap
  t: T
  apps: AppsT
  onSelect: (id: string) => void
}) {
  if (groups.length === 0) return null
  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={t.inspector.connections} />
      <div className="flex flex-col gap-3">
        {groups.map((group) => (
          <div key={group.key} className="flex flex-col">
            <h3 className="px-2 pb-1 text-[13px] text-secondary">
              {group.key === "mail" ? t.mail : LABEL[group.key](t.inspector)}
            </h3>
            <ul className="m-0 flex list-none flex-col p-0">
              {group.rows.map((row) => (
                <Row
                  key={row.key}
                  row={row}
                  map={map}
                  t={t}
                  apps={apps}
                  onSelect={onSelect}
                />
              ))}
            </ul>
          </div>
        ))}
      </div>
    </section>
  )
}
