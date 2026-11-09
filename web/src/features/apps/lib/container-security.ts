/** Splits a comma (or whitespace) separated list as typed in the container form. */
export function splitList(raw: string): string[] {
  return raw
    .split(/[\s,]+/)
    .map((x) => x.trim())
    .filter(Boolean)
}

export const formCapAdd = (form: { capAdd: string }) =>
  splitList(form.capAdd).map((c) => c.toUpperCase())

export const formDevices = (form: { devices: string }) =>
  splitList(form.devices)
