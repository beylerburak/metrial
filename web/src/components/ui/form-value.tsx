import { useEffect, useRef } from "react"

/**
 * The form side of a custom control: an invisible native input laid under it, so the value is in
 * the form data, `required` blocks the submit with the browser's message at the control, and the
 * form's change events fire. The parent must be `relative`.
 */
export function FormValue({
  name,
  value,
  required,
  disabled,
  onFocus,
}: {
  name?: string
  value: string
  required?: boolean
  disabled?: boolean
  /** The browser focuses the first invalid field; hand the focus to the real control. */
  onFocus?: () => void
}) {
  const ref = useRef<HTMLInputElement>(null)
  const last = useRef(value)

  useEffect(() => {
    if (last.current === value) return
    last.current = value
    ref.current?.dispatchEvent(new Event("change", { bubbles: true }))
  }, [value])

  return (
    <input
      ref={ref}
      tabIndex={-1}
      aria-hidden
      autoComplete="off"
      name={name}
      value={value}
      required={required}
      disabled={disabled}
      onChange={() => {}}
      onFocus={onFocus}
      className="pointer-events-none absolute inset-x-0 bottom-0 h-px w-full opacity-0"
    />
  )
}
