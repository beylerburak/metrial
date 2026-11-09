import { LockIcon } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { gitDeployMessages } from "../messages"
import type { BuildSettings, SiteRuntime } from "../types"

/** Command, publish directory and variable names of the build step, read-only. */
export function BuildSummary({
  build,
  runtime,
}: {
  build: BuildSettings
  runtime: SiteRuntime
}) {
  const { build: t } = useMessages(gitDeployMessages)
  const where = runtime === "node" ? t.runsIn : t.publishes

  if (!build.command) {
    return (
      <div className="flex flex-col gap-1">
        <span className="text-secondary">{t.none}</span>
        {build.publish_dir !== "." ? (
          <span className="text-secondary">{where(build.publish_dir)}</span>
        ) : null}
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-1.5">
      <code className="font-mono text-xs leading-5 break-all text-gray-alpha-700">
        {build.command}
      </code>
      <span className="text-secondary">
        {where(build.publish_dir)}
        {build.env.length > 0 ? ` · ${t.variables(build.env.length)}` : ""}
      </span>
      {build.env.length > 0 ? (
        <div className="flex flex-wrap gap-1">
          {build.env.map((v) => (
            <Badge
              key={v.key}
              variant="secondary"
              size="sm"
              className="font-mono"
            >
              {v.secret ? <LockIcon /> : null}
              {v.key}
            </Badge>
          ))}
        </div>
      ) : null}
    </div>
  )
}
