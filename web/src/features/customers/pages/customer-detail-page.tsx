import {
  ActivityIcon,
  LayoutDashboardIcon,
  LogInIcon,
  MoreHorizontalIcon,
  PencilIcon,
  Trash2Icon,
  UsersIcon,
} from "lucide-react"
import { Fragment, useState } from "react"
import { useNavigate, useParams, useSearchParams } from "react-router"
import { toast } from "sonner"

import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { CustomerActivitySection } from "@/features/activity"
import { useImpersonate, useIsAdmin } from "@/features/auth"
import {
  CustomerSubscriptions,
  type Subscription,
} from "@/features/subscriptions"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  DeleteCustomerDialog,
  EditCustomerPeek,
} from "../components/customer-dialogs"
import { CustomerSummary } from "../components/customer-summary"
import { LoginsSection } from "../components/logins-section"
import { useCustomer } from "../hooks/use-customer-mutations"
import { customersMessages } from "../messages"
import type { Customer } from "../types"

const TABS = ["overview", "access", "activity"] as const

export function CustomerDetailPage() {
  const { id } = useParams<{ id: string }>()
  const query = useCustomer<Subscription>(Number(id) || 0)
  const t = useMessages(customersMessages)
  const common = useMessages(commonMessages)
  const localize = useLocalizedPath()
  const navigate = useNavigate()
  const errorMessage = useErrorMessage()
  const impersonate = useImpersonate()
  // Staff manage customers but cannot delete them.
  const isAdmin = useIsAdmin()
  const [editing, setEditing] = useState<Customer | null>(null)
  const [deleting, setDeleting] = useState<Customer | null>(null)
  const customer = query.data
  const [search, setSearch] = useSearchParams()
  const tab = TABS.find((x) => x === search.get("tab")) ?? "overview"

  return (
    <Page
      title={customer ? customer.name : t.detail.title}
      description={customer ? <CustomerMeta customer={customer} /> : undefined}
      actions={
        customer ? (
          <>
            <Button
              variant="outline"

              disabled={impersonate.isPending}
              onClick={() =>
                impersonate.mutate(customer.id, {
                  onSuccess: () => void navigate(localize("/subscriptions")),
                  onError: (error) =>
                    toast.error(
                      errorMessage(error, { 400: t.impersonate.failed })
                    ),
                })
              }
            >
              <LogInIcon />
              {t.impersonate.action}
            </Button>
            <Button
              variant="outline"

              onClick={() => setEditing(customer)}
            >
              <PencilIcon />
              {common.edit}
            </Button>
            {isAdmin ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={t.actionsFor(customer.name)}
                  >
                    <MoreHorizontalIcon size={18} strokeWidth={1.5} />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem
                    variant="destructive"
                    onSelect={() => setDeleting(customer)}
                  >
                    <Trash2Icon />
                    {t.deleteDialog.submit}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </>
        ) : null
      }
      tabs={
        <Tabs
          value={tab}
          onValueChange={(next) =>
            setSearch(next === "overview" ? {} : { tab: next }, {
              replace: true,
            })
          }
        >
          <TabsList variant="underlined">
            <TabsTrigger value="overview">
              <LayoutDashboardIcon size={18} strokeWidth={1.5} />
              {t.detail.tabs.overview}
            </TabsTrigger>
            <TabsTrigger value="access">
              <UsersIcon size={18} strokeWidth={1.5} />
              {t.detail.tabs.access}
            </TabsTrigger>
            <TabsTrigger value="activity">
              <ActivityIcon size={18} strokeWidth={1.5} />
              {t.detail.tabs.activity}
            </TabsTrigger>
          </TabsList>
        </Tabs>
      }
    >
      <QueryBoundary query={query} skeleton="detail">
        {(detail) =>
          tab === "overview" ? (
            <>
              <CustomerSubscriptions
                customerId={detail.id}
                subscriptions={detail.subscriptions}
              />
              <CustomerSummary
                customer={detail}
                onEdit={() => setEditing(detail)}
              />
            </>
          ) : tab === "access" ? (
            <LoginsSection customerId={detail.id} />
          ) : (
            <CustomerActivitySection customerId={detail.id} />
          )
        }
      </QueryBoundary>
      <EditCustomerPeek customer={editing} onClose={() => setEditing(null)} />
      {isAdmin ? (
        <DeleteCustomerDialog
          customer={deleting}
          onClose={() => setDeleting(null)}
          onDeleted={() => void navigate(localize("/customers"))}
        />
      ) : null}
    </Page>
  )
}

/** Muted meta line under the title: company, email (mailto) and phone, whichever are set. */
function CustomerMeta({ customer }: { customer: Customer }) {
  const parts = [
    customer.company,
    <a
      key="email"
      href={`mailto:${customer.email}`}
      className="underline-offset-4 hover:text-foreground hover:underline"
    >
      {customer.email}
    </a>,
    customer.phone,
  ].filter(Boolean)

  return (
    <>
      {parts.map((part, i) => (
        <Fragment key={i}>
          {i > 0 ? " · " : null}
          {part}
        </Fragment>
      ))}
    </>
  )
}
