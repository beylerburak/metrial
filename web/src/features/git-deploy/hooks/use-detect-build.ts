import { useMutation } from "@tanstack/react-query"

import { detectBuild } from "../api"

/** On demand: reads the site's subdirectory and suggests a build (nothing is changed). */
export function useDetectBuild(domainId: number) {
  return useMutation({
    mutationFn: () => detectBuild(domainId),
  })
}
