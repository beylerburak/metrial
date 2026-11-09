import { apiRequest } from "@/lib/api-client"

import type { DoctorReport } from "./types"

export const doctorQueryKey = ["doctor"] as const

export function fetchDoctor(): Promise<DoctorReport> {
  return apiRequest<DoctorReport>("/doctor")
}
