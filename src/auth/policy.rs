//! Which API routes a customer or staff actor may call. Deny by default: a route that is not
//! listed here answers 403 for customers and staff, so new routes are admin-only until someone
//! adds them. Staff may call every customer route (on every record, they are not scoped to a
//! customer) plus the explicit [`STAFF_ROUTES`].
//! Listed routes name the record their `{id}` addresses; the middleware checks ownership with
//! [`crate::core::access`] (another customer's record answers 404). `Own` routes take no id;
//! their handlers scope the result to the actor (lists, search, the actor's own account).

use axum::{
    extract::{FromRequestParts, MatchedPath, RawPathParams, Request, State},
    http::Method,
    middleware::Next,
    response::Response,
};

use crate::core::{
    Actor, Core, CoreError,
    access::{self, Target},
};
use crate::error::ApiError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// No record in the path; the handler scopes to the actor.
    Own,
    Subscription,
    Domain,
    CronJob,
    Database,
    Deployment,
    Backup,
    Mailbox,
    MailAlias,
    Stack,
    BackupDestination,
    Monitor,
    /// Admin only, listed to carve an exception out of a wider rule below it.
    Deny,
}

use Scope::*;

/// `(method or "*", path pattern, scope)`. A pattern ending in `/**` matches everything below.
pub const CUSTOMER_ROUTES: &[(&str, &str, Scope)] = &[
    // API tokens of one's own are for admins and staff; this comes before the account rule.
    ("*", "/account/tokens", Deny),
    ("*", "/account/tokens/{name}", Deny),
    // Own account and lists scoped by their handlers.
    ("*", "/account/**", Own),
    ("GET", "/subscriptions", Own),
    ("GET", "/databases", Own),
    ("GET", "/database-engines", Own),
    ("GET", "/adminer", Own),
    ("GET", "/certificates", Own),
    ("GET", "/actions", Own),
    ("GET", "/search", Own),
    ("GET", "/cron/preview", Own),
    ("GET", "/backups", Own),
    ("POST", "/backups", Own),
    ("POST", "/backups/restore", Own),
    ("GET", "/mailboxes", Own),
    // One subscription and what belongs to it.
    ("GET", "/subscriptions/{id}/stats", Subscription),
    ("GET", "/subscriptions/{id}/health", Subscription),
    ("GET", "/subscriptions/{id}/resources", Subscription),
    ("GET", "/subscriptions/{id}/map", Subscription),
    ("GET", "/subscriptions/{id}", Subscription),
    ("GET", "/subscriptions/{id}/git", Subscription),
    ("GET", "/subscriptions/{id}/deployments", Subscription),
    ("*", "/subscriptions/{id}/env", Subscription),
    ("*", "/subscriptions/{id}/databases", Subscription),
    ("*", "/subscriptions/{id}/php", Subscription),
    ("*", "/subscriptions/{id}/domains", Subscription),
    ("*", "/subscriptions/{id}/cron", Subscription),
    ("*", "/subscriptions/{id}/stacks", Subscription),
    ("POST", "/subscriptions/{id}/stacks/check", Subscription),
    ("*", "/stacks/{id}", Stack),
    ("*", "/stacks/{id}/**", Stack),
    ("GET", "/subscriptions/{id}/apps", Subscription),
    ("*", "/subscriptions/{id}/files", Subscription),
    ("*", "/subscriptions/{id}/files/**", Subscription),
    ("*", "/subscriptions/{id}/access", Subscription),
    ("GET", "/subscriptions/{id}/terminal", Subscription),
    ("GET", "/subscriptions/{id}/mail", Subscription),
    ("GET", "/subscriptions/{id}/mail/spam", Subscription),
    ("*", "/backup-schedules/{id}", Subscription),
    ("GET", "/subscriptions/{id}/backup-quota", Subscription),
    ("DELETE", "/backups/{id}", Backup),
    ("GET", "/backups/{id}/download", Backup),
    ("POST", "/backups/{id}/recovery-key", Backup),
    ("POST", "/subscriptions/{id}/backup-prune", Subscription),
    // Restore tests: customers read the results of their own subscriptions (starting one is
    // for admins and staff).
    ("GET", "/subscriptions/{id}/backups/drills", Subscription),
    ("GET", "/backup-destinations", Own),
    ("POST", "/backup-destinations", Own),
    ("GET", "/backup-destinations/google", Own),
    ("POST", "/backup-destinations/google/connect", Own),
    ("POST", "/backup-destinations/oauth/complete", Own),
    ("*", "/backup-destinations/{id}", BackupDestination),
    ("POST", "/backup-destinations/{id}/test", BackupDestination),
    (
        "POST",
        "/backup-destinations/{id}/picker",
        BackupDestination,
    ),
    ("*", "/mailboxes/{id}", Mailbox),
    ("*", "/mailboxes/{id}/password", Mailbox),
    ("*", "/mailboxes/{id}/webmail", Mailbox),
    ("*", "/mailboxes/{id}/spam", Mailbox),
    ("*", "/mail-aliases/{id}", MailAlias),
    // Mail on/off, removal and DKIM keys change server-wide mail setup: admin only. These
    // come before the `/domains/{id}/**` rule, which would otherwise let them through.
    ("POST", "/domains/{id}/mail/disable", Deny),
    ("DELETE", "/domains/{id}/mail", Deny),
    ("POST", "/domains/{id}/mail/dkim", Deny),
    ("*", "/domains/{id}/mail/webmail-cert", Deny),
    ("*", "/domains/{id}/mail/webmail-cert/issue", Deny),
    ("GET", "/deployments/{id}", Deployment),
    ("POST", "/deployments/{id}/rollback", Deployment),
    ("*", "/databases/{id}", Database),
    ("*", "/databases/{id}/**", Database),
    ("*", "/domains/{id}", Domain),
    ("*", "/domains/{id}/**", Domain),
    ("*", "/cron/{id}", CronJob),
    ("*", "/cron/{id}/**", CronJob),
];

/// What staff may do beyond the customer routes (which they may call on every record), and
/// the customer routes they may not. Looked up before [`CUSTOMER_ROUTES`], first match wins.
/// Routes without a record in the path are `Own`: core checks them (`require_operator`,
/// `require_admin`, the role of the addressed login). Everything unlisted is admin only:
/// users of role admin/staff, other people's tokens, settings, setup, import, services,
/// doctor, server-level security, database servers, DNS provider and Cloudflare accounts,
/// mail server and relays, mail migration, notification channels, backup destinations, backup
/// plans and Google OAuth, and deleting subscriptions, customers and plans.
pub const STAFF_ROUTES: &[(&str, &str, Scope)] = &[
    // Backup destinations (and Google OAuth) are the admin's, though customers manage their own.
    ("*", "/backup-destinations", Deny),
    ("*", "/backup-destinations/**", Deny),
    // Own API tokens.
    ("*", "/account/tokens", Own),
    ("*", "/account/tokens/{name}", Own),
    // Customers: list, show, create, update; never delete.
    ("GET", "/customers", Own),
    ("POST", "/customers", Own),
    ("GET", "/customers/{id}", Own),
    ("PUT", "/customers/{id}", Own),
    // Customer logins (core refuses the logins of admins and staff).
    ("GET", "/customers/{id}/users", Own),
    ("POST", "/customers/{id}/users", Own),
    ("POST", "/users/{id}/disable", Own),
    ("POST", "/users/{id}/enable", Own),
    ("POST", "/users/{id}/password", Own),
    ("POST", "/users/{id}/totp/reset", Own),
    // "Log in as customer", logged as `<staff email> as <customer>`.
    ("POST", "/customers/{id}/impersonate", Own),
    // Plans: read only.
    ("GET", "/plans", Own),
    // Subscriptions: create, change plan/owner/term, suspend/resume, tags, container tier
    // (core refuses `trusted`); never delete.
    ("POST", "/subscriptions", Own),
    ("PATCH", "/subscriptions/{id}", Subscription),
    ("POST", "/subscriptions/{id}/suspend", Subscription),
    ("POST", "/subscriptions/{id}/resume", Subscription),
    ("PUT", "/subscriptions/{id}/tags", Subscription),
    ("PUT", "/subscriptions/{id}/container-tier", Subscription),
    ("PUT", "/subscriptions/{id}/limits", Subscription),
    // Mail on/off per domain. Removing mail and DKIM keys stay admin only.
    ("POST", "/domains/{id}/mail/disable", Domain),
    // Builds of every site and the PHP versions list.
    ("GET", "/builds", Own),
    ("GET", "/php/versions", Own),
    // Restore tests of a subscription's backups: starting one.
    ("POST", "/subscriptions/{id}/backups/drill", Subscription),
    // ... and the overview of every subscription's (core refuses customers).
    ("GET", "/backups/drills", Own),
    // Threshold alerts: they go to the server-wide notification channels, so not for customers.
    ("*", "/subscriptions/{id}/monitors", Subscription),
    ("*", "/monitors/{id}", Monitor),
    // Read-only dashboard data.
    ("GET", "/server/overview", Own),
    ("GET", "/server/status", Own),
    // Search the web server logs of every site (core: `require_operator`).
    ("GET", "/logs/search", Own),
    // What needs attention across the server (core refuses customers).
    ("GET", "/attention", Own),
];

/// The status views (`GET` only) of one record. Everything else staff reach on a record (every
/// write, and reads of secrets, file contents, logs or output) is refused on a `trusted`
/// subscription (see [`access::check`]), so a new route is closed there until listed here.
pub const STATUS_READS: &[&str] = &[
    "/subscriptions/{id}",
    "/subscriptions/{id}/access",
    "/subscriptions/{id}/apps",
    "/subscriptions/{id}/backup-quota",
    "/subscriptions/{id}/backups/drills",
    "/subscriptions/{id}/cron",
    "/subscriptions/{id}/databases",
    "/subscriptions/{id}/deployments",
    "/subscriptions/{id}/domains",
    "/subscriptions/{id}/files",
    "/subscriptions/{id}/files/stat",
    "/subscriptions/{id}/files/usage",
    "/subscriptions/{id}/git",
    "/subscriptions/{id}/health",
    "/subscriptions/{id}/mail",
    "/subscriptions/{id}/mail/spam",
    "/subscriptions/{id}/map",
    "/subscriptions/{id}/monitors",
    "/subscriptions/{id}/php",
    "/subscriptions/{id}/resources",
    "/subscriptions/{id}/stacks",
    "/subscriptions/{id}/stats",
    "/backup-schedules/{id}",
    "/cron/{id}",
    "/databases/{id}/extensions",
    "/deployments/{id}",
    "/domains/{id}",
    "/domains/{id}/app",
    "/domains/{id}/build",
    "/domains/{id}/deployments",
    "/domains/{id}/dns",
    "/domains/{id}/git",
    "/domains/{id}/mail",
    "/domains/{id}/mail/dns",
    "/domains/{id}/mail/records",
    "/domains/{id}/mail/spam",
    "/domains/{id}/protection",
    "/domains/{id}/protection/auth",
    "/domains/{id}/protection/blocks",
    "/domains/{id}/protection/rewrites",
    "/domains/{id}/uptime",
    "/mailboxes/{id}",
    "/mailboxes/{id}/spam",
    "/stacks/{id}",
];

fn matches(pattern: &str, path: &str) -> bool {
    match pattern.strip_suffix("/**") {
        Some(prefix) => path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/')),
        None => pattern == path,
    }
}

/// The scope of a route for customers; `None` = admin only. `path` is the route pattern
/// (`/subscriptions/{id}`), without the `/api` prefix.
pub fn customer_scope(method: &Method, path: &str) -> Option<Scope> {
    CUSTOMER_ROUTES
        .iter()
        .find(|(m, p, _)| (*m == "*" || *m == method.as_str()) && matches(p, path))
        .map(|r| r.2)
        .filter(|s| *s != Deny)
}

/// The scope of a route for staff; `None` = admin only. Same input as [`customer_scope`].
pub fn staff_scope(method: &Method, path: &str) -> Option<Scope> {
    match STAFF_ROUTES
        .iter()
        .find(|(m, p, _)| (*m == "*" || *m == method.as_str()) && matches(p, path))
    {
        Some(r) => Some(r.2).filter(|s| *s != Deny),
        None => customer_scope(method, path),
    }
}

fn target(scope: Scope, id: i64) -> Option<Target> {
    Some(match scope {
        Own => return None,
        Subscription => Target::Subscription(id),
        Domain => Target::Domain(id),
        CronJob => Target::CronJob(id),
        Database => Target::Database(id),
        Deployment => Target::Deployment(id),
        Backup => Target::Backup(id),
        Mailbox => Target::Mailbox(id),
        MailAlias => Target::MailAlias(id),
        Stack => Target::Stack(id),
        BackupDestination => Target::BackupDestination(id),
        Monitor => Target::Monitor(id),
        Deny => return None,
    })
}

/// Middleware after [`super::require_auth`]: admins pass; staff reach the customer routes and
/// [`STAFF_ROUTES`] on every record; customers only reach listed routes and only their own
/// records.
pub async fn authorize(
    State(core): State<Core>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let actor = req
        .extensions()
        .get::<Actor>()
        .cloned()
        .ok_or(ApiError::Unauthorized)?;
    if actor.is_admin() {
        return Ok(next.run(req).await);
    }
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_string())
        .ok_or_else(CoreError::forbidden)?;
    let path = path.strip_prefix("/api").unwrap_or(&path);
    let scope = if actor.is_staff() {
        staff_scope(req.method(), path)
    } else {
        customer_scope(req.method(), path)
    }
    .ok_or_else(CoreError::forbidden)?;
    let (mut parts, body) = req.into_parts();
    if scope != Own {
        let params = RawPathParams::from_request_parts(&mut parts, &())
            .await
            .map_err(|_| CoreError::forbidden())?;
        let id = params
            .iter()
            .find(|(k, _)| *k == "id")
            .and_then(|(_, v)| v.parse::<i64>().ok());
        let target = id.and_then(|id| target(scope, id));
        let status = parts.method == Method::GET && STATUS_READS.contains(&path);
        match target {
            Some(t) if status => access::view(&core, &actor, t).await?,
            Some(t) => access::check(&core, &actor, t).await?,
            None => return Err(CoreError::not_found("record").into()),
        }
    }
    Ok(next.run(Request::from_parts(parts, body)).await)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_webmail_certificate_is_admin_only() {
        for (method, path) in [
            (Method::GET, "/domains/{id}/mail/webmail-cert"),
            (Method::POST, "/domains/{id}/mail/webmail-cert/issue"),
        ] {
            assert_eq!(customer_scope(&method, path), None, "{method} {path}");
            assert_eq!(staff_scope(&method, path), None, "{method} {path}");
        }
    }

    #[test]
    fn patterns() {
        assert!(matches("/domains/{id}/**", "/domains/{id}/ssl/letsencrypt"));
        assert!(!matches("/domains/{id}/**", "/domains/{id}"));
        assert!(!matches("/domains/{id}/**", "/domains/{id}x/a"));
        assert_eq!(customer_scope(&Method::GET, "/plans"), None);
        assert_eq!(customer_scope(&Method::GET, "/subscriptions"), Some(Own));
        assert_eq!(customer_scope(&Method::POST, "/subscriptions"), None);
        assert_eq!(customer_scope(&Method::DELETE, "/subscriptions/{id}"), None);
        assert_eq!(
            customer_scope(
                &Method::POST,
                "/subscriptions/{id}/files/uploads/{upload}/finish"
            ),
            Some(Subscription)
        );
        assert_eq!(
            customer_scope(&Method::POST, "/customers/{id}/impersonate"),
            None
        );
        // Mail on/off, mail removal, DKIM keys and backup targets stay admin only, even
        // under the `/domains/{id}/**` rule.
        for (m, p) in [
            (Method::POST, "/domains/{id}/mail/disable"),
            (Method::DELETE, "/domains/{id}/mail"),
            (Method::POST, "/domains/{id}/mail/dkim"),
            (Method::GET, "/backup-targets"),
        ] {
            assert_eq!(customer_scope(&m, p), None, "{m} {p}");
        }
        assert_eq!(
            customer_scope(&Method::POST, "/domains/{id}/mail/enable"),
            Some(Domain)
        );
        assert_eq!(
            customer_scope(&Method::GET, "/backups/{id}/download"),
            Some(Backup)
        );
        assert_eq!(
            customer_scope(&Method::PUT, "/mail-aliases/{id}"),
            Some(MailAlias)
        );
    }

    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The text inside the parentheses that open at `start` (just after `(`).
    fn balanced(s: &str, start: usize) -> &str {
        let mut depth = 1;
        for (i, c) in s[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return &s[start..start + i];
                    }
                }
                _ => {}
            }
        }
        panic!("unbalanced route call");
    }

    fn string_lets(src: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for line in src.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("let ")
                && let Some((name, value)) = rest.split_once('=')
            {
                let v = value.trim().trim_end_matches(';').trim();
                if v.starts_with('"') && v.ends_with('"') && v.len() >= 2 {
                    out.push((name.trim().to_string(), v[1..v.len() - 1].to_string()));
                }
            }
        }
        out
    }

    fn resolve_path(arg: &str, lets: &[(String, String)], file: &Path) -> String {
        let arg = arg.trim();
        let var = |n: &str| {
            lets.iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| panic!("{}: unknown route path {arg}", file.display()))
        };
        if arg.starts_with('"') {
            return arg.trim_matches('"').to_string();
        }
        // `&route("/x")`: the file's `base` plus the suffix.
        if let Some(inner) = arg.strip_prefix('&')
            && let Some(open) = inner.find("(\"")
        {
            let suffix = inner[open + 2..]
                .trim_end_matches(')')
                .trim_end_matches('"');
            return format!("{}{suffix}", var("base"));
        }
        var(arg)
    }

    /// Every `(METHOD, path)` the protected API registers, read from the router source, so
    /// a new route is covered without touching this test.
    pub(crate) fn protected_routes() -> Vec<(Method, String)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rs_files(&root.join("api"), &mut files);
        files.push(root.join("auth/account.rs"));
        let mut routes = Vec::new();
        for file in files {
            let src = std::fs::read_to_string(&file).unwrap();
            let lets = string_lets(&src);
            let mut at = 0;
            while let Some(i) = src[at..].find(".route(") {
                let start = at + i + ".route(".len();
                let call = balanced(&src, start);
                at = start + call.len();
                let (path, rest) = call
                    .split_once(',')
                    .unwrap_or_else(|| panic!("{}: odd route call", file.display()));
                let path = resolve_path(path, &lets, &file);
                let mut found = false;
                for m in ["get", "post", "put", "patch", "delete"] {
                    let needle = format!("{m}(");
                    let hit = rest.match_indices(&needle).any(|(j, _)| {
                        j == 0
                            || !rest.as_bytes()[j - 1].is_ascii_alphanumeric()
                                && rest.as_bytes()[j - 1] != b'_'
                    });
                    if hit {
                        found = true;
                        routes.push((m.to_uppercase().parse::<Method>().unwrap(), path.clone()));
                    }
                }
                assert!(found, "{}: no method for {path}", file.display());
            }
        }
        routes.sort_by(|a, b| (a.1.as_str(), a.0.as_str()).cmp(&(b.1.as_str(), b.0.as_str())));
        routes.dedup();
        routes
    }

    #[test]
    fn route_source_is_readable_and_listed_rules_exist() {
        let routes = protected_routes();
        assert!(routes.len() > 60, "only {} routes found", routes.len());
        assert!(routes.contains(&(Method::GET, "/plans".to_string())));
        assert!(routes.contains(&(
            Method::POST,
            "/subscriptions/{id}/files/uploads/{upload}/finish".to_string()
        )));
        // No stale rule: every allowlist entry matches at least one real route.
        for (m, p, _) in CUSTOMER_ROUTES.iter().chain(STAFF_ROUTES) {
            assert!(
                routes
                    .iter()
                    .any(|(rm, rp)| (*m == "*" || *m == rm.as_str()) && matches(p, rp)),
                "rule {m} {p} matches no route"
            );
        }
    }

    /// Admin-only routes must stay admin-only: changing this list is a deliberate decision.
    #[test]
    fn admin_surfaces_stay_closed() {
        for (m, p) in protected_routes() {
            let admin_only = [
                "/plans",
                "/customers",
                "/users",
                "/server",
                "/notifications",
                "/doctor",
                "/settings",
                "/setup",
                "/notification-channels",
                "/services",
                "/tokens",
                "/updates",
            ]
            .iter()
            .any(|prefix| p == *prefix || p.starts_with(&format!("{prefix}/")))
                || (p == "/subscriptions" && m == Method::POST)
                || (p == "/subscriptions/{id}" && m != Method::GET)
                || p.ends_with("/suspend")
                || p.ends_with("/resume");
            if admin_only {
                assert_eq!(customer_scope(&m, &p), None, "{m} {p} must be admin only");
            }
        }
    }

    fn staff_allows(m: Method, p: &str) -> bool {
        staff_scope(&m, p).is_some()
    }

    #[test]
    fn staff_gets_the_customer_routes_and_the_listed_extras() {
        // Everything customers may call, on every record, except backup destinations.
        for (m, p) in protected_routes() {
            match customer_scope(&m, &p) {
                Some(scope) if p.starts_with("/backup-destinations") => {
                    assert_eq!(
                        staff_scope(&m, &p),
                        None,
                        "{m} {p} (customer scope {scope:?})"
                    );
                }
                Some(scope) => assert_eq!(staff_scope(&m, &p), Some(scope), "{m} {p}"),
                None => {}
            }
        }
        for (m, p) in [
            (Method::GET, "/subscriptions"),
            (Method::GET, "/subscriptions/{id}"),
            (
                Method::POST,
                "/subscriptions/{id}/files/uploads/{upload}/finish",
            ),
            (Method::POST, "/domains/{id}/ssl/wildcard"),
            (Method::POST, "/domains/{id}/ssl/self-signed"),
            (Method::GET, "/subscriptions/{id}/terminal"),
            (Method::POST, "/mailboxes/{id}/webmail"),
            (Method::POST, "/databases/{id}/adminer"),
            (Method::POST, "/backups/restore"),
            (Method::GET, "/backups/{id}/download"),
            (Method::GET, "/actions"),
            (Method::GET, "/search"),
            (Method::POST, "/account/password"),
            (Method::GET, "/account/tokens"),
            (Method::POST, "/account/tokens"),
            (Method::PUT, "/account/tokens/{name}"),
            (Method::DELETE, "/account/tokens/{name}"),
            (Method::GET, "/customers"),
            (Method::POST, "/customers"),
            (Method::GET, "/customers/{id}"),
            (Method::PUT, "/customers/{id}"),
            (Method::GET, "/customers/{id}/users"),
            (Method::POST, "/customers/{id}/users"),
            (Method::POST, "/users/{id}/disable"),
            (Method::POST, "/users/{id}/enable"),
            (Method::POST, "/users/{id}/password"),
            (Method::POST, "/users/{id}/totp/reset"),
            (Method::POST, "/customers/{id}/impersonate"),
            (Method::GET, "/plans"),
            (Method::POST, "/subscriptions"),
            (Method::PATCH, "/subscriptions/{id}"),
            (Method::POST, "/subscriptions/{id}/suspend"),
            (Method::POST, "/subscriptions/{id}/resume"),
            (Method::PUT, "/subscriptions/{id}/tags"),
            (Method::PUT, "/subscriptions/{id}/container-tier"),
            (Method::PUT, "/subscriptions/{id}/limits"),
            (Method::POST, "/domains/{id}/mail/enable"),
            (Method::POST, "/domains/{id}/mail/disable"),
            (Method::GET, "/server/overview"),
            (Method::GET, "/server/status"),
            (Method::GET, "/attention"),
        ] {
            assert!(staff_allows(m.clone(), p), "staff must reach {m} {p}");
        }
    }

    #[test]
    fn staff_is_denied_the_admin_surfaces() {
        for (m, p) in [
            (Method::GET, "/settings"),
            (Method::PUT, "/settings"),
            (Method::GET, "/setup"),
            (Method::GET, "/tokens"),
            (Method::POST, "/tokens"),
            (Method::PUT, "/tokens/{name}"),
            (Method::DELETE, "/tokens/{name}"),
            (Method::GET, "/team"),
            (Method::POST, "/team"),
            (Method::DELETE, "/users/{id}"),
            (Method::DELETE, "/subscriptions/{id}"),
            (Method::POST, "/plans"),
            (Method::PUT, "/plans/{id}"),
            (Method::DELETE, "/plans/{id}"),
            (Method::DELETE, "/customers/{id}"),
            (Method::GET, "/database-servers"),
            (Method::PUT, "/database-servers/{engine}"),
            (Method::GET, "/dns-providers"),
            (Method::POST, "/dns-providers"),
            (Method::GET, "/cloudflare"),
            (Method::GET, "/notification-channels"),
            (Method::GET, "/services"),
            (Method::GET, "/doctor"),
            (Method::GET, "/import/sources"),
            (Method::GET, "/firewall"),
            (Method::GET, "/bans"),
            (Method::GET, "/security/overview"),
            (Method::GET, "/mail/server"),
            (Method::GET, "/mail/relays"),
            (Method::GET, "/mail/sources"),
            (Method::GET, "/mail/remote-domains"),
            (Method::DELETE, "/domains/{id}/mail"),
            (Method::POST, "/domains/{id}/mail/dkim"),
            (Method::GET, "/backup-targets"),
            (Method::GET, "/backup-destinations"),
            (Method::POST, "/backup-destinations"),
            (Method::GET, "/backup-destinations/google"),
            (Method::POST, "/backup-destinations/google/connect"),
            (Method::POST, "/backup-destinations/oauth/complete"),
            (Method::PUT, "/backup-destinations/{id}"),
            (Method::GET, "/backup-plans"),
            (Method::POST, "/backup-plans"),
            (Method::GET, "/notifications"),
            (Method::GET, "/mail/spam"),
            (Method::GET, "/updates"),
            (Method::PUT, "/updates"),
            (Method::POST, "/updates/check"),
            (Method::POST, "/updates/install"),
        ] {
            assert!(!staff_allows(m.clone(), p), "staff must not reach {m} {p}");
        }
    }

    /// What staff may call that customers may not is exactly this list: changing it is a
    /// deliberate decision.
    #[test]
    fn staff_extras_are_exactly_the_documented_ones() {
        let mut extras: Vec<String> = protected_routes()
            .into_iter()
            .filter(|(m, p)| staff_scope(m, p).is_some() && customer_scope(m, p).is_none())
            .map(|(m, p)| format!("{m} {p}"))
            .collect();
        extras.sort();
        let mut want: Vec<String> = [
            "GET /account/tokens",
            "POST /account/tokens",
            "PUT /account/tokens/{name}",
            "DELETE /account/tokens/{name}",
            "GET /builds",
            "GET /customers",
            "POST /customers",
            "GET /customers/{id}",
            "PUT /customers/{id}",
            "GET /customers/{id}/users",
            "POST /customers/{id}/users",
            "POST /customers/{id}/impersonate",
            "POST /domains/{id}/mail/disable",
            "GET /logs/search",
            "GET /php/versions",
            "GET /plans",
            "POST /subscriptions",
            "PATCH /subscriptions/{id}",
            "PUT /subscriptions/{id}/container-tier",
            "PUT /subscriptions/{id}/limits",
            "POST /subscriptions/{id}/resume",
            "POST /subscriptions/{id}/suspend",
            "POST /subscriptions/{id}/backups/drill",
            "GET /backups/drills",
            "PUT /subscriptions/{id}/tags",
            "GET /server/overview",
            "GET /server/status",
            "GET /attention",
            "GET /subscriptions/{id}/monitors",
            "POST /subscriptions/{id}/monitors",
            "PATCH /monitors/{id}",
            "DELETE /monitors/{id}",
            "POST /users/{id}/disable",
            "POST /users/{id}/enable",
            "POST /users/{id}/password",
            "POST /users/{id}/totp/reset",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        want.sort();
        assert_eq!(extras, want);
    }
}
