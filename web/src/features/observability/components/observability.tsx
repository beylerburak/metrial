import {
  BellRingIcon,
  ChartLineIcon,
  CpuIcon,
  HeartPulseIcon,
  ScrollTextIcon,
} from "lucide-react"
import { useState } from "react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useIsOperator } from "@/features/auth"
import { useDomains } from "@/features/domains"
import { useMessages } from "@/i18n"

import { alertsMessages } from "../alerts-messages"
import { observabilityMessages } from "../messages"
import { Alerts } from "./alerts"
import { LogViewer } from "./log-viewer"
import { Resources, Traffic } from "./traffic"
import { UptimePanel } from "./uptime"

const ALL = "all"
type View = "traffic" | "resources" | "logs" | "uptime" | "alerts"

/**
 * Monitoring tab of the subscription page, a toolbar (view
 * pills on the left; domain and period on the right) above dashboard tiles. Traffic covers
 * every domain of the subscription ("All domains", the default) or one; logs and uptime are
 * always per domain, so they fall back to the first domain while "All domains" is selected.
 */
export function Observability({ subscriptionId }: { subscriptionId: number }) {
  const t = useMessages(observabilityMessages)
  const alerts = useMessages(alertsMessages)
  // Alerts go to the server-wide channels: for admins and staff only.
  const operator = useIsOperator()
  const domains = useDomains(subscriptionId)
  const [view, setView] = useState<View>("traffic")
  const [selected, setSelected] = useState<number | typeof ALL>(ALL)
  const [days, setDays] = useState(1)
  const first = domains.data?.[0]?.id
  const perDomain = selected === ALL ? first : selected
  const trafficDomain = selected === ALL ? undefined : selected
  const withAll = view === "traffic"

  const picker =
    view === "resources" || view === "alerts" ? null : (
      <Select
        value={withAll ? String(selected) : perDomain ? String(perDomain) : ""}
        onValueChange={(v) => setSelected(v === ALL ? ALL : Number(v))}
      >
        <SelectTrigger aria-label={t.domain} className="w-56">
          <SelectValue placeholder={t.domain} />
        </SelectTrigger>
        <SelectContent>
          {withAll ? <SelectItem value={ALL}>{t.all}</SelectItem> : null}
          {domains.data?.map((d) => (
            <SelectItem value={String(d.id)} key={d.id}>
              {d.name}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    )

  return (
    <Tabs
      value={view}
      onValueChange={(next) => setView(next as View)}
      className="gap-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <TabsList variant="muted-pill">
          <TabsTrigger value="traffic">
            <ChartLineIcon strokeWidth={1.5} />
            {t.traffic}
          </TabsTrigger>
          <TabsTrigger value="resources">
            <CpuIcon strokeWidth={1.5} />
            {t.resources}
          </TabsTrigger>
          <TabsTrigger value="logs">
            <ScrollTextIcon strokeWidth={1.5} />
            {t.logs}
          </TabsTrigger>
          <TabsTrigger value="uptime">
            <HeartPulseIcon strokeWidth={1.5} />
            {t.uptime}
          </TabsTrigger>
          {operator ? (
            <TabsTrigger value="alerts">
              <BellRingIcon strokeWidth={1.5} />
              {alerts.tab}
            </TabsTrigger>
          ) : null}
        </TabsList>
        <div className="flex flex-wrap items-center gap-2">
          {picker}
          {view === "traffic" ? (
            <SegmentedControl
              aria-label={t.days}
              value={String(days)}
              onValueChange={(v) => setDays(Number(v))}
              options={[
                { value: "1", label: t.day },
                { value: "7", label: t.week },
                { value: "30", label: t.month },
              ]}
            />
          ) : null}
        </div>
      </div>
      <TabsContent value="traffic">
        <Traffic
          key={trafficDomain ?? ALL}
          subscriptionId={subscriptionId}
          domain={trafficDomain}
          days={days}
        />
      </TabsContent>
      <TabsContent value="resources">
        <Resources subscriptionId={subscriptionId} />
      </TabsContent>
      <TabsContent value="logs">
        {perDomain ? <LogViewer key={perDomain} domain={perDomain} /> : null}
      </TabsContent>
      <TabsContent value="uptime">
        {perDomain ? <UptimePanel key={perDomain} domain={perDomain} /> : null}
      </TabsContent>
      {operator ? (
        <TabsContent value="alerts">
          <Alerts subscriptionId={subscriptionId} />
        </TabsContent>
      ) : null}
    </Tabs>
  )
}
