import { useIsAdmin } from "@/features/auth"
import { useSettings } from "@/features/settings"

/**
 * The panel's public URL from the settings (full admins), else the address in the browser;
 * staff cannot read the settings.
 */
export function usePanelUrl(): string {
  const isAdmin = useIsAdmin()
  const settings = useSettings({ enabled: isAdmin })
  const url = settings.data?.settings.find((s) => s.key === "public_url")?.value
  return url || window.location.origin
}
