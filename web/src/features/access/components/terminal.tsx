import { useEffect, useRef, useState } from "react"
import { Terminal as Xterm } from "@xterm/xterm"
import { FitAddon } from "@xterm/addon-fit"
import "@xterm/xterm/css/xterm.css"
import { useMessages } from "@/i18n"
import { accessMessages } from "../messages"
export default function Terminal({ id }: { id: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const [closed, setClosed] = useState(false)
  const t = useMessages(accessMessages)
  useEffect(() => {
    const el = ref.current!
    const term = new Xterm({
      cursorBlink: true,
      fontSize: 13,
      // Fallback until the code font has loaded; xterm measures cells once per font change.
      fontFamily: "ui-monospace, monospace",
    })
    const mono = getComputedStyle(document.documentElement)
      .getPropertyValue("--app-font-mono")
      .trim()
    void document.fonts.load(`13px ${mono}`).then(() => {
      term.options.fontFamily = mono
    })
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.open(el)
    const ws = new WebSocket(
      `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/api/subscriptions/${id}/terminal`
    )
    ws.binaryType = "arraybuffer"
    const resize = () => {
      fit.fit()
      if (ws.readyState === WebSocket.OPEN)
        ws.send(JSON.stringify({ cols: term.cols, rows: term.rows }))
    }
    const theme = () => {
      const style = getComputedStyle(el)
      term.options.theme = {
        background: style.backgroundColor,
        foreground: style.color,
        cursor: style.color,
      }
      resize()
    }
    const observer = new ResizeObserver(resize)
    observer.observe(el)
    const colors = new MutationObserver(theme)
    colors.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["class", "style"],
    })
    theme()
    ws.onopen = () => {
      resize()
      term.focus()
    }
    ws.onmessage = (e) => {
      if (e.data instanceof ArrayBuffer) term.write(new Uint8Array(e.data))
    }
    ws.onclose = () => setClosed(true)
    ws.onerror = () => setClosed(true)
    const input = term.onData((data) => {
      if (ws.readyState === WebSocket.OPEN)
        ws.send(new TextEncoder().encode(data))
    })
    return () => {
      observer.disconnect()
      colors.disconnect()
      input.dispose()
      ws.onclose = null
      ws.onerror = null
      if (ws.readyState === WebSocket.OPEN) ws.close()
      else ws.onopen = () => ws.close()
      term.dispose()
    }
  }, [id])
  return (
    <div className="stack min-h-0 flex-1">
      <div
        ref={ref}
        className="min-h-0 flex-1 overflow-hidden bg-background p-3 text-foreground"
      />
      {closed && (
        <p
          role="status"
          className="shrink-0 border-t border-gray-alpha-100 px-3 py-2 text-xm text-secondary"
        >
          {t.closed}
        </p>
      )}
    </div>
  )
}
