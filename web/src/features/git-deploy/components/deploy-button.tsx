import { PlayIcon } from "lucide-react"
import type { ComponentProps } from "react"

import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { useStartDeployment } from "../hooks/use-site-git-mutations"
import { gitDeployMessages } from "../messages"

type DeployButtonProps = Omit<
  ComponentProps<typeof Button>,
  "onClick" | "children"
> & {
  domainId: number
  /** A deployment of the site is queued or running. */
  busy: boolean
  /** Suspended subscriptions refuse deployments. */
  suspended: boolean
  label?: string
}

/** "Deploy now" for one site. */
export function DeployButton({
  domainId,
  busy,
  suspended,
  label,
  ...props
}: DeployButtonProps) {
  const t = useMessages(gitDeployMessages)
  const deploy = useStartDeployment(domainId)
  const working = busy || deploy.isPending

  return (
    <Button
      {...props}
      disabled={working || suspended}
      onClick={() => deploy.mutate()}
    >
      {working ? <Spinner /> : <PlayIcon strokeWidth={1.5} />}
      {label ?? t.deploy}
    </Button>
  )
}
