import { useQuery } from "@tanstack/react-query"

import { doctorQueryKey, fetchDoctor } from "../api"

export function useDoctor() {
  return useQuery({ queryKey: doctorQueryKey, queryFn: fetchDoctor })
}
