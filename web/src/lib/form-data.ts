export function readString(form: FormData, name: string): string {
  return String(form.get(name) ?? "").trim()
}

export function readInt(form: FormData, name: string): number {
  return Number.parseInt(readString(form, name), 10)
}
