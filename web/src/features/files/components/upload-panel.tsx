import {
  CheckIcon,
  CircleAlertIcon,
  RotateCwIcon,
  UploadIcon,
  XIcon,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"
import { Spinner } from "@/components/ui/spinner"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"

import type { useUploads } from "../hooks/use-uploads"
import { formatBytes } from "../lib/format"
import { filesMessages } from "../messages"

type UploadPanelProps = ReturnType<typeof useUploads>

/** Floating list of uploads with per-file progress, retry and cancel. */
export function UploadPanel({
  items,
  cancel,
  retry,
  clearFinished,
}: UploadPanelProps) {
  const t = useMessages(filesMessages).uploads
  const locale = INTL_LOCALES[useLocale()]
  if (items.length === 0) {
    return null
  }
  const finished = items.some((i) =>
    ["done", "failed", "cancelled"].includes(i.status)
  )

  return (
    <section
      aria-label={t.title}
      className="fixed right-6 bottom-6 z-40 flex w-[22rem] max-w-[calc(100vw-3rem)] flex-col rounded-card-outer border border-gray-alpha-150 bg-popover text-popover-foreground shadow-lg"
    >
      <header className="flex items-center gap-2 border-b border-gray-alpha-150 px-4 py-2.5">
        <UploadIcon className="size-4 text-muted-foreground" />
        <h2 className="flex-1 text-sm font-medium">{t.title}</h2>
        {finished ? (
          <Button variant="ghost" size="2xs" onClick={clearFinished}>
            {t.dismiss}
          </Button>
        ) : null}
      </header>
      <ul className="flex max-h-72 flex-col divide-y divide-gray-alpha-150 overflow-y-auto">
        {items.map((item) => {
          const percent = item.size ? (item.sent / item.size) * 100 : 100
          return (
            <li
              key={item.key}
              className="flex flex-col gap-1.5 px-4 py-2.5"
              data-upload={item.name}
            >
              <div className="flex items-center gap-2 text-sm">
                <span className="min-w-0 flex-1 truncate" title={item.path}>
                  {item.name}
                </span>
                {item.status === "uploading" ? (
                  <Spinner className="size-3.5 text-muted-foreground" />
                ) : item.status === "done" ? (
                  <CheckIcon
                    className="size-4 text-chart-2"
                    aria-label={t.done}
                  />
                ) : item.status === "failed" ? (
                  <CircleAlertIcon
                    className="size-4 text-error"
                    aria-label={t.failed}
                  />
                ) : null}
                {item.status === "failed" ? (
                  <Button
                    variant="ghost"
                    size="icon-2xs"
                    onClick={() => retry(item.key)}
                    aria-label={t.retry}
                    title={t.retry}
                  >
                    <RotateCwIcon />
                  </Button>
                ) : null}
                {item.status === "waiting" ||
                item.status === "uploading" ||
                item.status === "failed" ? (
                  <Button
                    variant="ghost"
                    size="icon-2xs"
                    onClick={() => cancel(item.key)}
                    aria-label={t.cancel}
                    title={t.cancel}
                  >
                    <XIcon />
                  </Button>
                ) : null}
              </div>
              {item.status === "uploading" || item.status === "waiting" ? (
                <Progress value={percent} aria-label={item.name} />
              ) : null}
              <p className="text-caption text-muted-foreground tabular-nums">
                {item.status === "failed"
                  ? item.error
                  : item.status === "cancelled"
                    ? t.cancelled
                    : item.status === "waiting"
                      ? t.waiting
                      : `${formatBytes(item.sent, locale)} / ${formatBytes(item.size, locale)}`}
              </p>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
