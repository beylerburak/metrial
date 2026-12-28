import { useQuery } from "@tanstack/react-query"

import { SettingsRow } from "@/components/shared/settings-rows"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"
import { apiRequest } from "@/lib/api-client"

import { domainsMessages } from "../messages"

type TailscaleState =
  "connected" | "signed_out" | "disconnected" | "not_installed" | "unavailable"

type Status = {
  state: TailscaleState
  tailnet: string | null
  server: string | null
  addresses: string[]
}

export function TailscaleStatus() {
  const { tailscale: t } = useMessages(domainsMessages)
  const isAdmin = useIsAdmin()
  const { data, isError } = useQuery({
    queryKey: ["server-tailscale"],
    queryFn: () => apiRequest<Status>("/server/tailscale"),
    enabled: isAdmin,
  })
  if (!isAdmin) return null

  return (
    <SettingsRow
      title={t.title}
      description={
        <div className="flex flex-col gap-1">
          <p>
            {data
              ? t.states[data.state]
              : isError
                ? t.states.unavailable
                : t.loading}
          </p>
          {data?.state === "connected" ? (
            <dl className="flex flex-col">
              <div>
                <dt className="inline font-medium">{t.network} </dt>
                <dd className="inline">{data.tailnet ?? t.unknown}</dd>
              </div>
              <div>
                <dt className="inline font-medium">{t.server} </dt>
                <dd className="inline">{data.server ?? t.unknown}</dd>
              </div>
              <div>
                <dt className="inline font-medium">{t.addresses} </dt>
                <dd className="inline">
                  {data.addresses.join(", ") || t.unknown}
                </dd>
              </div>
            </dl>
          ) : null}
          <p>{t.access}</p>
        </div>
      }
    />
  )
}
