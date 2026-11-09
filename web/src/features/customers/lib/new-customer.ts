import { readString } from "@/lib/form-data"

import type { NewCustomer } from "../types"

/** Maps the customer form to the API payload; empty optional fields become null on the server. */
export function toNewCustomer(form: FormData): NewCustomer {
  return {
    name: readString(form, "name"),
    email: readString(form, "email"),
    phone: readString(form, "phone"),
    company: readString(form, "company"),
    notes: readString(form, "notes"),
  }
}
