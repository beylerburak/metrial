import { useMessages } from "@/i18n"

import { alertsMessages } from "../alerts-messages"
import type { MonitorMetric } from "../types"

const METRICS: readonly string[] = [
  "cpu_percent",
  "memory_percent",
  "disk_percent",
  "http_5xx_percent",
  "uptime_down_minutes",
]

/**
 * Words an alert rule (`CPU above 80% for 10 min`) in the current language; returns null
 * when the values are not a known rule (the caller falls back to stored text).
 */
export function useMonitorCondition() {
  const t = useMessages(alertsMessages)
  return (
    metric: unknown,
    threshold: unknown,
    minutes: unknown
  ): string | null => {
    if (
      typeof metric !== "string" ||
      !METRICS.includes(metric) ||
      typeof threshold !== "number" ||
      typeof minutes !== "number"
    ) {
      return null
    }
    return t.condition(metric as MonitorMetric, threshold, minutes)
  }
}
