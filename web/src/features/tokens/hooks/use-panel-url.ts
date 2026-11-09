import { useSettings } from "@/features/settings"

/** The panel's public URL from the settings, else the address in the browser. */
export function usePanelUrl(): string {
  const settings = useSettings()
  const url = settings.data?.settings.find((s) => s.key === "public_url")?.value
  return url || window.location.origin
}
