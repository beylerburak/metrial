//! `metrial user ...` and `metrial token ...`: logins (admin, staff and customer logins) and API
//! tokens. Not exposed over MCP on purpose: credentials stay on the shell.

use super::args::Args;
use super::output::{Table, opt_time, time};
use super::run::{read_password, show};
use crate::core::{
    Actor, Core, CoreResult, customers, tokens,
    users::{self, Invite, NewUser, User},
};

#[derive(Debug, PartialEq)]
pub enum UserOp {
    List {
        customer: Option<String>,
    },
    Add {
        email: String,
        name: String,
        password_stdin: bool,
        /// Customer id or email: a customer login instead of a panel login.
        customer: Option<String>,
        /// `admin` (default) or `staff`: the role of a panel login. Not with `--customer`.
        role: Option<String>,
        /// No password: print a set-password link.
        invite: bool,
    },
    Remove(String),
    Disable(String),
    Enable(String),
    /// Without `--password-stdin`: prints a reset link.
    ResetPassword {
        user: String,
        password_stdin: bool,
    },
    TotpReset(String),
    TokenList,
    TokenCreate {
        name: String,
        customer: Option<String>,
        /// An admin or staff login (id or email) that owns the token: it acts with its role.
        user: Option<String>,
        /// `never`, `30d`, `90d`, `1y` or `YYYY-MM-DD`; none means never.
        expires: Option<String>,
    },
    TokenEnable(String),
    TokenDisable(String),
    TokenRevoke(String),
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<UserOp, String>> {
    let op = match (noun, verb) {
        ("user", "list") => (|| {
            Ok(UserOp::List {
                customer: a.value("customer")?,
            })
        })(),
        ("user", "add") => (|| {
            let op = UserOp::Add {
                email: a.required("email")?,
                name: a.required_value("name")?,
                password_stdin: a.switch("password-stdin")?,
                customer: a.value("customer")?,
                role: a.value("role")?,
                invite: a.switch("invite")?,
            };
            if let UserOp::Add {
                password_stdin: true,
                invite: true,
                ..
            } = op
            {
                return Err("use either --password-stdin or --invite".to_string());
            }
            if let UserOp::Add {
                customer: Some(_),
                role: Some(_),
                ..
            } = op
            {
                return Err("use either --customer or --role".to_string());
            }
            Ok(op)
        })(),
        ("user", "remove") => (|| {
            let key = a.required("user")?;
            super::parse::confirmed(a, "user remove")?;
            Ok(UserOp::Remove(key))
        })(),
        ("user", "disable") => a.required("user").map(UserOp::Disable),
        ("user", "enable") => a.required("user").map(UserOp::Enable),
        ("user", "reset-password") => (|| {
            Ok(UserOp::ResetPassword {
                user: a.required("user")?,
                password_stdin: a.switch("password-stdin")?,
            })
        })(),
        ("user", "totp-reset") => a.required("user").map(UserOp::TotpReset),
        ("token", "list") => Ok(UserOp::TokenList),
        ("token", "create") => (|| {
            let op = UserOp::TokenCreate {
                name: a.required("name")?,
                customer: a.value("customer")?,
                user: a.value("user")?,
                expires: a.value("expires")?,
            };
            if let UserOp::TokenCreate {
                customer: Some(_),
                user: Some(_),
                ..
            } = op
            {
                return Err("use either --customer or --user".to_string());
            }
            Ok(op)
        })(),
        ("token", "enable") => a.required("name").map(UserOp::TokenEnable),
        ("token", "disable") => a.required("name").map(UserOp::TokenDisable),
        ("token", "revoke") => (|| {
            let name = a.required("name")?;
            super::parse::confirmed(a, "token revoke")?;
            Ok(UserOp::TokenRevoke(name))
        })(),
        _ => return None,
    };
    Some(op)
}

async fn customer_id(core: &Core, key: Option<String>) -> CoreResult<Option<i64>> {
    match key {
        Some(k) => Ok(Some(customers::find(core, &k).await?.id)),
        None => Ok(None),
    }
}

fn link(base: &str, invite: &Invite) -> String {
    let mail = if invite.emailed {
        ", emailed to the user"
    } else {
        ""
    };
    format!(
        "{base}{} (valid until {}{mail})",
        invite.path,
        time(&invite.expires_at)
    )
}

pub async fn run(core: &Core, op: UserOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        UserOp::List { customer } => {
            let list = match customer_id(core, customer).await? {
                Some(id) => users::list_for_customer(core, actor, id).await?,
                None => users::list(core).await?,
            };
            show(as_json, &list, |u| user_table(u));
        }
        UserOp::Add {
            email,
            name,
            password_stdin,
            customer,
            role,
            invite,
        } => {
            let customer_id = customer_id(core, customer).await?;
            let role = role.as_deref().map(users::PanelRole::parse).transpose()?;
            let password = if invite {
                None
            } else {
                Some(read_password(password_stdin)?)
            };
            let input = NewUser {
                email,
                name,
                password,
                customer_id,
                role,
            };
            let created = users::add(core, actor, input).await?;
            let base = crate::core::settings::public_url(core)
                .await
                .unwrap_or_default();
            show(as_json, &created, |c| {
                let mut out = format!("user created: {} ({})\n", c.user.email, c.user.role);
                if let Some(i) = &c.invite {
                    out += &format!("set-password link, shown only once:\n{}\n", link(&base, i));
                }
                out
            });
        }
        UserOp::Remove(key) => {
            let user = users::remove(core, actor, &key).await?;
            show(as_json, &user, |u| format!("user removed: {}\n", u.email));
        }
        UserOp::Disable(key) => {
            let id = users::find(core, &key).await?.id;
            let user = users::set_disabled(core, actor, id, true).await?;
            show(as_json, &user, |u| format!("user disabled: {}\n", u.email));
        }
        UserOp::Enable(key) => {
            let id = users::find(core, &key).await?.id;
            let user = users::set_disabled(core, actor, id, false).await?;
            show(as_json, &user, |u| format!("user enabled: {}\n", u.email));
        }
        UserOp::ResetPassword {
            user,
            password_stdin,
        } => {
            let id = users::find(core, &user).await?.id;
            let password = if password_stdin {
                Some(read_password(true)?)
            } else {
                None
            };
            let reset = users::reset_password(core, actor, id, password).await?;
            let base = crate::core::settings::public_url(core)
                .await
                .unwrap_or_default();
            show(as_json, &reset, |r| match &r.invite {
                Some(i) => format!("reset link, shown only once:\n{}\n", link(&base, i)),
                None => "password changed; all sessions of the user ended\n".to_string(),
            });
        }
        UserOp::TotpReset(key) => {
            let id = users::find(core, &key).await?.id;
            let user = users::totp_reset(core, actor, id).await?;
            show(as_json, &user, |u| {
                format!("two-factor authentication removed: {}\n", u.email)
            });
        }
        UserOp::TokenList => show(as_json, &tokens::list(core).await?, |list| {
            let mut t = Table::new(&[
                "ID",
                "NAME",
                "KEY",
                "SCOPE",
                "CREATED",
                "LAST USED",
                "EXPIRES",
                "ENABLED",
            ]);
            for k in list {
                t.row(vec![
                    k.id.to_string(),
                    k.name.clone(),
                    k.hint
                        .as_ref()
                        .map_or_else(|| "-".into(), |h| format!("******{h}")),
                    scope(k.customer_id, k.user_email.as_deref()),
                    time(&k.created_at),
                    opt_time(&k.last_used_at),
                    k.expires_at.as_ref().map_or_else(|| "never".into(), time),
                    if k.enabled { "yes" } else { "no" }.into(),
                ]);
            }
            t.render()
        }),
        UserOp::TokenCreate {
            name,
            customer,
            user,
            expires,
        } => {
            let customer_id = customer_id(core, customer).await?;
            let expires_at = match &expires {
                Some(input) => tokens::parse_expiry(input, chrono::Utc::now())?,
                None => None,
            };
            let created = match user {
                Some(key) => {
                    let owner = users::find(core, &key).await?;
                    tokens::create_for_user(core, actor, &name, owner.id, expires_at).await?
                }
                None => tokens::create_scoped(core, actor, &name, customer_id, expires_at).await?,
            };
            show(as_json, &created, |c| {
                let expiry = c.info.expires_at.as_ref().map_or_else(
                    || "never expires".into(),
                    |at| format!("expires {}", time(at)),
                );
                format!(
                    "token {} ({}, {expiry}) created; it is shown only once:\n{}\n",
                    c.info.name,
                    scope(c.info.customer_id, c.info.user_email.as_deref()),
                    c.token
                )
            });
        }
        UserOp::TokenEnable(name) => {
            let token = tokens::set_enabled(core, actor, &name, true).await?;
            show(as_json, &token, |t| format!("token enabled: {}\n", t.name));
        }
        UserOp::TokenDisable(name) => {
            let token = tokens::set_enabled(core, actor, &name, false).await?;
            show(as_json, &token, |t| format!("token disabled: {}\n", t.name));
        }
        UserOp::TokenRevoke(name) => {
            let token = tokens::revoke(core, actor, &name).await?;
            show(as_json, &token, |t| format!("token revoked: {}\n", t.name));
        }
    }
    Ok(())
}

/// Whose power a token has: a customer's, a login's (its role) or an admin's.
fn scope(customer_id: Option<i64>, user_email: Option<&str>) -> String {
    match (customer_id, user_email) {
        (Some(id), _) => format!("customer #{id}"),
        (None, Some(email)) => format!("user {email}"),
        (None, None) => "admin".into(),
    }
}

fn user_table(list: &[User]) -> String {
    let mut t = Table::new(&[
        "ID",
        "EMAIL",
        "NAME",
        "ROLE",
        "CUSTOMER",
        "2FA",
        "STATUS",
        "LAST LOGIN",
    ]);
    for u in list {
        t.row(vec![
            u.id.to_string(),
            u.email.clone(),
            u.name.clone(),
            u.role.clone(),
            u.customer_id.map(|c| c.to_string()).unwrap_or_default(),
            if u.totp_enabled { "on" } else { "off" }.into(),
            if u.disabled {
                "disabled"
            } else if !u.has_password {
                "invited"
            } else {
                "active"
            }
            .into(),
            opt_time(&u.last_login_at),
        ]);
    }
    t.render()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Result<UserOp, String> {
        let raw: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        let mut a = Args::parse(&raw[2..])?;
        parse(&raw[0], &raw[1], &mut a).unwrap()
    }

    #[test]
    fn parses() {
        assert_eq!(
            parse_line("user add a@b.c --name Ann --password-stdin").unwrap(),
            UserOp::Add {
                email: "a@b.c".into(),
                name: "Ann".into(),
                password_stdin: true,
                customer: None,
                role: None,
                invite: false,
            }
        );
        assert_eq!(
            parse_line("user add s@b.c --name Sam --role staff --invite").unwrap(),
            UserOp::Add {
                email: "s@b.c".into(),
                name: "Sam".into(),
                password_stdin: false,
                customer: None,
                role: Some("staff".into()),
                invite: true,
            }
        );
        assert!(parse_line("user add s@b.c --name Sam --role staff --customer 4").is_err());
        assert_eq!(
            parse_line("user add c@d.e --name C --customer 4 --invite").unwrap(),
            UserOp::Add {
                email: "c@d.e".into(),
                name: "C".into(),
                password_stdin: false,
                customer: Some("4".into()),
                role: None,
                invite: true,
            }
        );
        assert!(parse_line("user add c@d.e --name C --invite --password-stdin").is_err());
        assert!(parse_line("user remove 3").is_err());
        assert_eq!(
            parse_line("user remove 3 --yes").unwrap(),
            UserOp::Remove("3".into())
        );
        assert_eq!(
            parse_line("user disable 3").unwrap(),
            UserOp::Disable("3".into())
        );
        assert_eq!(
            parse_line("user reset-password a@b.c").unwrap(),
            UserOp::ResetPassword {
                user: "a@b.c".into(),
                password_stdin: false
            }
        );
        assert_eq!(
            parse_line("user totp-reset 2").unwrap(),
            UserOp::TotpReset("2".into())
        );
        assert_eq!(
            parse_line("token create ci --customer acme@x.test").unwrap(),
            UserOp::TokenCreate {
                name: "ci".into(),
                customer: Some("acme@x.test".into()),
                user: None,
                expires: None
            }
        );
        assert_eq!(
            parse_line("token create ops --user sam@x.test --expires 30d").unwrap(),
            UserOp::TokenCreate {
                name: "ops".into(),
                customer: None,
                user: Some("sam@x.test".into()),
                expires: Some("30d".into())
            }
        );
        assert!(parse_line("token create ops --user 2 --customer 3").is_err());
        assert_eq!(
            parse_line("token create ci --expires 90d").unwrap(),
            UserOp::TokenCreate {
                name: "ci".into(),
                customer: None,
                user: None,
                expires: Some("90d".into())
            }
        );
        assert_eq!(
            parse_line("token disable ci").unwrap(),
            UserOp::TokenDisable("ci".into())
        );
        assert_eq!(
            parse_line("token enable ci").unwrap(),
            UserOp::TokenEnable("ci".into())
        );
        assert_eq!(parse_line("token list").unwrap(), UserOp::TokenList);
        assert!(parse_line("token revoke ci").is_err());
    }
}
