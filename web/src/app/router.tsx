import {
  createBrowserRouter,
  Navigate,
  Outlet,
  type RouteObject,
} from "react-router"

import {
  InvitePage,
  LoginPage,
  RequireAdmin,
  RequireAuth,
  RequireGuest,
  RequireOperator,
} from "@/features/auth"
import { BansPage, FirewallPage, SecurityPage } from "@/features/security"
import { BackupStoragePage } from "@/features/backups"
import { ActivityPage } from "@/features/activity"
import { CustomerDetailPage, CustomersPage } from "@/features/customers"
import { DashboardPage } from "@/features/dashboard"
import { BuildsSettingsPage } from "@/features/builds"
import { DatabaseServersPage } from "@/features/databases"
import { DoctorPage } from "@/features/doctor"
import { LogsPage } from "@/features/logs"
import { FileEditorPage, SubscriptionFilesPage } from "@/features/files"
import { DnsProvidersPage } from "@/features/dns-providers"
import { CloudflarePage } from "@/features/cloudflare"
import { ImportPage, RunPage } from "@/features/import"
import { NotificationChannelsPage } from "@/features/notify-channels"
import { MailServerPage } from "@/features/mail"
import { RECORD_PATHS } from "@/features/panel-view"
import { PlansPage } from "@/features/plans"
import { ServicesPage } from "@/features/services"
import {
  EmailSettingsPage,
  GeneralSettingsPage,
  SettingsPage,
} from "@/features/settings"
import {
  SubscriptionDetailPage,
  ProjectSummaryPage,
  SubscriptionsPage,
} from "@/features/subscriptions"
import { SetupPage } from "@/features/setup"
import { TeamPage } from "@/features/team"
import { TokensPage } from "@/features/tokens"
import { UpdatesPage } from "@/features/updates"
import { DesignSystemPage } from "@/features/design-system"
import { WorkspaceLayout, type PageHandle } from "@/features/workspace"
import { ActivityRoute, OwnRoute, RecordRoute, Redirect } from "./redirects"
import {
  LOCALES,
  LocaleProvider,
  localePrefix,
  localizePath,
  type Locale,
  type RecordTerm,
} from "@/i18n"

const page = (navKey: PageHandle["navKey"]): PageHandle => ({ navKey })

function appRoutes(locale: Locale): RouteObject[] {
  return [
    {
      element: <RequireGuest />,
      children: [{ path: "login", element: <LoginPage /> }],
    },
    { path: "invite/:token", element: <InvitePage /> },
    {
      element: <RequireAuth />,
      children: [
        {
          element: <WorkspaceLayout />,
          children: [
            {
              // Admins and staff.
              element: <RequireOperator />,
              children: [
                {
                  index: true,
                  element: <DashboardPage />,
                  handle: page("overview"),
                },
                {
                  path: "customers",
                  element: <CustomersPage />,
                  handle: page("customers"),
                },
                {
                  path: "customers/:id",
                  element: <CustomerDetailPage />,
                  handle: page("customers"),
                },
                {
                  path: "plans",
                  element: <PlansPage />,
                  handle: page("plans"),
                },
                {
                  // Staff have no Tools & Settings: the log search is in their sidebar.
                  path: "settings/logs",
                  element: <LogsPage />,
                  handle: page("logs"),
                },
              ],
            },
            {
              // Full admins: Tools & Settings, the team, the design gallery.
              element: <RequireAdmin />,
              children: [
                {
                  path: "settings",
                  element: <SettingsPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/setup",
                  element: <SetupPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/general",
                  element: <GeneralSettingsPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/builds",
                  element: <BuildsSettingsPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/email",
                  element: <EmailSettingsPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/notifications",
                  element: <NotificationChannelsPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/team",
                  element: <TeamPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/tokens",
                  element: <TokensPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/mail",
                  element: <MailServerPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/cloudflare",
                  element: <CloudflarePage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/dns-providers",
                  element: <DnsProvidersPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/import",
                  element: <ImportPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/import/runs/:id",
                  element: <RunPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/backups",
                  element: <BackupStoragePage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/security",
                  element: <SecurityPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/firewall",
                  element: <FirewallPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/ip-bans",
                  element: <BansPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/services",
                  element: <ServicesPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/updates",
                  element: <UpdatesPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/diagnostics",
                  element: <DoctorPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/activity",
                  element: <ActivityPage />,
                  handle: page("settings"),
                },
                {
                  path: "design-system",
                  element: <DesignSystemPage />,
                  handle: page("settings"),
                },
                {
                  path: "settings/database-servers",
                  element: <DatabaseServersPage />,
                  handle: page("settings"),
                },
                // Old top-level URLs (customers land on their projects instead).
                { path: "certificates", element: <Redirect to="/" /> },
                {
                  path: "databases",
                  element: <Redirect to="/settings/database-servers" />,
                },
                {
                  path: "security",
                  element: <Redirect to="/settings/security" />,
                },
                {
                  path: "backups",
                  element: <Redirect to="/settings/backups" />,
                },
                { path: "mail", element: <Redirect to="/settings/mail" /> },
                {
                  path: "notification-channels",
                  element: <Redirect to="/settings/notifications" />,
                },
                {
                  path: "dns-providers",
                  element: <Redirect to="/settings/dns-providers" />,
                },
                {
                  path: "services",
                  element: <Redirect to="/settings/services" />,
                },
                {
                  path: "doctor",
                  element: <Redirect to="/settings/diagnostics" />,
                },
                { path: "tokens", element: <Redirect to="/settings/tokens" /> },
              ],
            },
            {
              path: "projects",
              element: (
                <OwnRoute>
                  <ProjectSummaryPage />
                </OwnRoute>
              ),
              handle: page("projects"),
            },
            {
              path: "subscriptions",
              element: <SubscriptionsPage />,
              handle: page("subscriptions"),
            },
            ...recordRoutes("project", "projects"),
            ...recordRoutes("subscription", "subscriptions"),
            {
              path: "activity",
              element: <ActivityRoute />,
              handle: page("activity"),
            },
          ],
        },
      ],
    },
    { path: "*", element: <Navigate to={localizePath("/", locale)} replace /> },
  ]
}

/** The pages of one record, the same under `/projects` and `/subscriptions`. */
function recordRoutes(
  term: RecordTerm,
  navKey: PageHandle["navKey"]
): RouteObject[] {
  return [
    { path: "", element: <SubscriptionDetailPage /> },
    { path: "/files", element: <SubscriptionFilesPage /> },
    { path: "/files/edit", element: <FileEditorPage /> },
  ].map(({ path, element }) => ({
    path: `${RECORD_PATHS[term].slice(1)}/:id${path}`,
    element: <RecordRoute term={term}>{element}</RecordRoute>,
    handle: page(navKey),
  }))
}

/** Default locale at `/`, every other locale under `/<locale>`. */
export const router = createBrowserRouter(
  [...LOCALES]
    .sort((a, b) => localePrefix(b).length - localePrefix(a).length)
    .map((locale) => ({
      path: localePrefix(locale) || "/",
      element: (
        <LocaleProvider locale={locale}>
          <Outlet />
        </LocaleProvider>
      ),
      children: appRoutes(locale),
    }))
)
