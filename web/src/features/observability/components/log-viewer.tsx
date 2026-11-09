import { useEffect, useState } from "react"
import { useQuery } from "@tanstack/react-query"
import { useMessages } from "@/i18n"
import { RefreshCwIcon, SearchIcon } from "lucide-react"
import { CopyButton } from "@/components/shared/copy-button"
import { QueryError } from "@/components/shared/query-error"
import {
  PaneBar,
  PaneBody,
  PaneEmpty,
  PaneFooter,
  ToolPanes,
} from "@/components/shared/tool-panes"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { logs } from "../api"
import { observabilityMessages } from "../messages"
export function LogViewer({ domain }: { domain: number }) {
  const t = useMessages(observabilityMessages)
  const [kind, setKind] = useState("access"),
    [filter, setFilter] = useState(""),
    [status, setStatus] = useState(""),
    [lines, setLines] = useState(200),
    [follow, setFollow] = useState(false)
  const [live, setLive] = useState<string[]>([]),
    [failed, setFailed] = useState(false)
  const params = new URLSearchParams({
    kind,
    lines: String(lines),
    filter,
    ...(status && kind === "access" ? { status } : {}),
  }).toString()
  const query = useQuery({
    queryKey: ["logs", domain, params],
    queryFn: () => logs(domain, params),
    enabled: !follow,
  })
  useEffect(() => {
    if (!follow) return
    const source = new EventSource(
      `/api/domains/${domain}/logs/follow?${params}`
    )
    let current: string[] = []
    source.addEventListener("snapshot", (e) => {
      setFailed(false)
      current = (JSON.parse((e as MessageEvent).data) as string[]).slice(-1000)
      setLive(current)
    })
    source.addEventListener("lines", (e) => {
      setFailed(false)
      current = [
        ...current,
        ...(JSON.parse((e as MessageEvent).data) as string[]),
      ].slice(-1000)
      setLive(current)
    })
    source.onerror = () => setFailed(true)
    return () => source.close()
  }, [domain, params, follow])
  const shown = follow ? live : (query.data?.lines ?? [])
  const kinds = [
    { value: "access", label: t.access },
    { value: "error", label: t.nginxError },
    { value: "php-error", label: t.phpError },
    { value: "php-slow", label: t.phpSlow },
    { value: "node", label: t.node },
  ]
  return (
    <ToolPanes height="h-[min(640px,calc(100dvh-20rem))]">
      <PaneBar
        title={
          <Select value={kind} onValueChange={setKind}>
            <SelectTrigger size="sm" aria-label={t.kind} className="w-44">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {kinds.map((k) => (
                <SelectItem key={k.value} value={k.value}>
                  {k.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      >
        <InputGroup className="h-8 w-56 rounded-lg">
          <InputGroupAddon>
            <SearchIcon />
          </InputGroupAddon>
          <InputGroupInput
            aria-label={t.filter}
            placeholder={t.filterPlaceholder}
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            maxLength={512}
          />
        </InputGroup>
        {kind === "access" && (
          <Input
            size="sm"
            aria-label={t.status}
            placeholder={t.status}
            type="number"
            min={100}
            max={599}
            value={status}
            onChange={(e) => setStatus(e.target.value)}
            className="w-28"
          />
        )}
        <Select
          value={String(lines)}
          onValueChange={(v) => setLines(Number(v))}
        >
          <SelectTrigger size="sm" aria-label={t.lines} className="w-32">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {[100, 200, 500, 1000].map((n) => (
              <SelectItem key={n} value={String(n)}>
                {t.lineCount(n)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label={t.refresh}
          title={t.refresh}
          onClick={() => void query.refetch()}
          disabled={follow || query.isFetching}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
        </Button>
      </PaneBar>
      <PaneBody>
        {query.isError ? (
          <div className="p-3">
            <QueryError error={query.error} />
          </div>
        ) : shown.length ? (
          <>
            <div className="absolute top-2 right-2 z-1">
              <CopyButton
                value={shown.join("\n")}
                label={t.copy}
                copiedLabel={t.copied}
                size="icon-xs"
                variant="outline"
                className="bg-background"
              />
            </div>
            <pre className="min-h-full p-3 pr-12 font-mono text-xm leading-5 [overflow-wrap:anywhere] whitespace-pre-wrap text-foreground">
              {shown.join("\n")}
            </pre>
          </>
        ) : (
          <PaneEmpty>{t.logEmpty}</PaneEmpty>
        )}
      </PaneBody>
      <PaneFooter>
        {follow && failed ? (
          <span role="status" className="text-xm text-error">
            {t.liveError}
          </span>
        ) : (
          <span className="text-xm text-subtle tabular-nums">
            {t.lineCount(shown.length)}
          </span>
        )}
        <label className="ml-auto hstack shrink-0 cursor-pointer items-center gap-1.5 text-xm font-medium text-secondary">
          {t.follow}
          <Switch
            size="sm"
            checked={follow}
            onCheckedChange={(v) => setFollow(v === true)}
          />
        </label>
      </PaneFooter>
    </ToolPanes>
  )
}
