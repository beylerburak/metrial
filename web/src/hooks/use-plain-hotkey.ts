import { useEffect, useRef } from "react"

const EDITABLE =
  "input, textarea, select, [contenteditable]:not([contenteditable=false])"
const OVERLAY = "[role=dialog], [role=alertdialog], [role=menu]"

/** True while the user is typing, or a dialog, sheet or menu has taken over the keyboard. */
export function keyboardIsBusy(event: KeyboardEvent): boolean {
  if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing) {
    return true
  }
  const target = event.target
  if (target instanceof Element && target.closest(EDITABLE)) return true
  return document.querySelector(OVERLAY) !== null
}

/**
 * Calls `handler` for a bare key press (Shift allowed, for `?`). Ignored while focus is in a
 * field, with Ctrl/Meta/Alt held, or while a dialog, sheet or menu is open.
 * `keys` is matched against `event.key`; the handler may return `false` to leave the event alone.
 */
export function usePlainHotkey(
  keys: string | string[],
  handler: (event: KeyboardEvent) => void | false
) {
  const handlerRef = useRef(handler)
  useEffect(() => {
    handlerRef.current = handler
  })
  const list = Array.isArray(keys) ? keys.join("\u0000") : keys
  useEffect(() => {
    const wanted = list.split("\u0000")
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || !wanted.includes(event.key)) return
      if (keyboardIsBusy(event)) return
      if (handlerRef.current(event) !== false) event.preventDefault()
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [list])
}
