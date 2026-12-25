use serde::{Deserialize, Serialize};

/// Who performs an operation; written to the action log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Actor {
    /// A panel admin logged in to the web UI.
    User { id: i64, email: String },
    /// A panel staff login (an employee/operator): reaches every customer's subscriptions,
    /// but only the admin operations that are allowed to staff explicitly.
    Staff { id: i64, email: String },
    /// Someone on the server's shell (`metrial <noun> <verb>`, `metrial mcp` over stdio).
    Cli,
    /// The HTTP MCP endpoint, authenticated by the named API token.
    Mcp { token: String },
    /// The panel itself (startup recovery, scheduled jobs).
    System,
    /// A git host calling the push webhook.
    Webhook,
    /// A customer login, or an admin acting as a customer ("log in as customer", then
    /// `impersonator` is the admin's email). Sees only that customer's subscriptions.
    Customer {
        id: i64,
        email: String,
        customer_id: i64,
        impersonator: Option<String>,
    },
    /// The HTTP MCP endpoint (or a remote CLI) with an API token scoped to one customer.
    CustomerToken { token: String, customer_id: i64 },
    /// The HTTP MCP endpoint (or a remote CLI) with an API token owned by a staff login.
    StaffToken { token: String, user_id: i64 },
}

impl Actor {
    pub fn kind(&self) -> &'static str {
        match self {
            Actor::User { .. } | Actor::Staff { .. } => "user",
            Actor::Cli => "cli",
            Actor::Mcp { .. } => "mcp",
            Actor::System => "system",
            Actor::Webhook => "webhook",
            Actor::Customer { .. } => "customer",
            Actor::CustomerToken { .. } | Actor::StaffToken { .. } => "mcp",
        }
    }

    /// The customer this actor is confined to; `None` for admins, staff and the panel itself.
    pub fn customer_scope(&self) -> Option<i64> {
        match self {
            Actor::Customer { customer_id, .. } | Actor::CustomerToken { customer_id, .. } => {
                Some(*customer_id)
            }
            _ => None,
        }
    }

    /// Full admin power (web admins, `cli`, admin tokens, the panel itself). False for staff
    /// and customers, so every plain `require_admin` stays closed to staff.
    pub fn is_admin(&self) -> bool {
        self.customer_scope().is_none() && !self.is_staff()
    }

    /// A staff login or a token owned by one.
    pub fn is_staff(&self) -> bool {
        matches!(self, Actor::Staff { .. } | Actor::StaffToken { .. })
    }

    /// Admin or staff: not confined to one customer.
    pub fn is_operator(&self) -> bool {
        self.is_admin() || self.is_staff()
    }

    pub fn label(&self) -> String {
        match self {
            Actor::User { email, .. } | Actor::Staff { email, .. } => email.clone(),
            Actor::Mcp { token }
            | Actor::CustomerToken { token, .. }
            | Actor::StaffToken { token, .. } => format!("mcp:{token}"),
            Actor::Customer {
                email,
                impersonator: Some(admin),
                ..
            } => format!("{admin} as {email}"),
            Actor::Customer { email, .. } => email.clone(),
            other => other.kind().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let user = Actor::User {
            id: 1,
            email: "a@b.c".into(),
        };
        assert_eq!((user.kind(), user.label().as_str()), ("user", "a@b.c"));
        let mcp = Actor::Mcp {
            token: "claude".into(),
        };
        assert_eq!((mcp.kind(), mcp.label().as_str()), ("mcp", "mcp:claude"));
        assert_eq!(Actor::Cli.label(), "cli");
        assert_eq!(Actor::Webhook.label(), "webhook");
        let customer = Actor::Customer {
            id: 2,
            email: "c@d.e".into(),
            customer_id: 7,
            impersonator: None,
        };
        assert_eq!(customer.label(), "c@d.e");
        assert_eq!(customer.customer_scope(), Some(7));
        let as_customer = Actor::Customer {
            id: 1,
            email: "c@d.e".into(),
            customer_id: 7,
            impersonator: Some("a@b.c".into()),
        };
        assert_eq!(
            (as_customer.kind(), as_customer.label().as_str()),
            ("customer", "a@b.c as c@d.e")
        );
        let token = Actor::CustomerToken {
            token: "ci".into(),
            customer_id: 7,
        };
        assert_eq!(token.label(), "mcp:ci");
        assert!(!token.is_admin() && Actor::Cli.is_admin() && user.is_admin());
    }

    #[test]
    fn staff_is_an_unscoped_operator_but_not_an_admin() {
        let staff = Actor::Staff {
            id: 4,
            email: "s@b.c".into(),
        };
        assert_eq!((staff.kind(), staff.label().as_str()), ("user", "s@b.c"));
        let token = Actor::StaffToken {
            token: "ops".into(),
            user_id: 4,
        };
        assert_eq!((token.kind(), token.label().as_str()), ("mcp", "mcp:ops"));
        for a in [&staff, &token] {
            assert_eq!(a.customer_scope(), None);
            assert!(a.is_staff() && a.is_operator() && !a.is_admin());
        }
        let customer = Actor::CustomerToken {
            token: "ci".into(),
            customer_id: 7,
        };
        assert!(!customer.is_operator() && !customer.is_staff());
        for a in [
            Actor::Cli,
            Actor::System,
            Actor::User {
                id: 1,
                email: "a@b.c".into(),
            },
            Actor::Mcp { token: "t".into() },
        ] {
            assert!(a.is_admin() && a.is_operator() && !a.is_staff());
        }
    }
}
