//! Host names that belong to the panel and its server-wide services.

use super::normalize;
use crate::core::{Actor, Core, CoreError, CoreResult, mail::migration, network, settings, setup};
use crate::hosting::{tls::name_covered, webmail_host};

/// Only an explicit user request can trigger the name preflight. Replay and renewal
/// callers skip it even when an operator started the job.
pub(crate) fn user_request(actor: &Actor) -> Option<&Actor> {
    (!matches!(actor, Actor::System | Actor::Webhook)).then_some(actor)
}

pub(crate) struct ReservedNames {
    server: Vec<String>,
    mail_aliases: Vec<String>,
}

impl ReservedNames {
    pub(crate) async fn load(core: &Core) -> CoreResult<Self> {
        let (panel, public_url, mail, aliases) = tokio::try_join!(
            setup::panel_state(core),
            async { Ok(settings::public_url(core).await) },
            async { Ok(network::mail_hostname(core).await) },
            migration::list_hosts(core),
        )?;
        let public_host = public_url
            .and_then(|u| reqwest::Url::parse(&u).ok())
            .and_then(|u| u.host_str().map(str::to_string));
        let mut names: Vec<_> = panel
            .host
            .into_iter()
            .chain(panel.aliases)
            .chain(panel.db_ui_host)
            .chain(public_host)
            .collect();
        names.extend(names.iter().map(|h| webmail_host(h)).collect::<Vec<_>>());
        names.extend(mail);
        names.push(core.mail.hostname.clone());
        names.extend(network::system_hostname());
        Ok(Self {
            server: names.iter().map(|h| normalize(h)).collect(),
            mail_aliases: aliases.iter().map(|a| normalize(&a.name)).collect(),
        })
    }

    /// Without a mail migration's aliases: the old server's host name may well be a domain
    /// that is being imported or restored.
    fn server_only(mut self) -> Self {
        self.mail_aliases.clear();
        self
    }

    pub(crate) fn check(&self, names: &[String]) -> CoreResult<()> {
        for name in names {
            let pattern = normalize(name);
            let reserved = if pattern.starts_with("*.") {
                // Imported mail aliases can sit inside a customer's own wildcard.
                self.server
                    .iter()
                    .find(|h| name_covered(std::slice::from_ref(&pattern), h))
            } else {
                self.server
                    .iter()
                    .chain(&self.mail_aliases)
                    .find(|h| **h == pattern)
            };
            if let Some(reserved) = reserved {
                return Err(CoreError::conflict(format!(
                    "{name} is reserved for a server service ({reserved})"
                )));
            }
        }
        Ok(())
    }
}

/// Refuses a new domain on a name the server itself answers on (it would take over, or
/// break, the panel's own virtual host). Imports and restores pass `mail_aliases = false`.
pub(crate) async fn check_domain(
    core: &Core,
    name: &str,
    www: bool,
    mail_aliases: bool,
) -> CoreResult<()> {
    let mut names = vec![name.to_string()];
    if www {
        names.push(format!("www.{name}"));
    }
    let reserved = ReservedNames::load(core).await?;
    if mail_aliases {
        reserved.check(&names)
    } else {
        reserved.server_only().check(&names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_hosts_match_case_trailing_dot_and_tls_wildcards() {
        let reserved = ReservedNames {
            server: vec![
                "panel.example.com".into(),
                "mail.example.net".into(),
                "webmail.panel.example.com".into(),
                "server".into(),
            ],
            mail_aliases: vec![],
        };
        for name in [
            "Panel.EXAMPLE.COM.",
            " mail.example.net. ",
            "WEBMAIL.PANEL.EXAMPLE.COM.",
            "Server.",
            "*.EXAMPLE.COM.",
            "*.panel.example.com.",
        ] {
            assert!(reserved.check(&[name.into()]).is_err(), "{name}");
        }
        for name in [
            "web.example.com",
            "example.com",
            "notpanel.example.com",
            "*.com",
        ] {
            assert!(reserved.check(&[name.into()]).is_ok(), "{name}");
        }
    }

    #[test]
    fn recovery_ignores_mail_aliases_but_not_server_names() {
        let reserved = ReservedNames {
            server: vec!["panel.example.com".into()],
            mail_aliases: vec!["old.example.net".into()],
        }
        .server_only();
        assert!(reserved.check(&["old.example.net".into()]).is_ok());
        assert!(reserved.check(&["panel.example.com".into()]).is_err());
    }

    #[test]
    fn mail_aliases_are_reserved_only_as_exact_names() {
        let reserved = ReservedNames {
            server: vec!["panel.example.net".into()],
            mail_aliases: vec!["imap.customer.example".into()],
        };
        assert!(
            reserved
                .check(&["*.customer.example".into(), "customer.example".into()])
                .is_ok()
        );
        assert!(reserved.check(&["*.example.net".into()]).is_err());
        assert!(
            reserved
                .check(&[" IMAP.Customer.Example. ".into()])
                .is_err()
        );
    }

    #[test]
    fn system_actors_do_not_trigger_user_preflight() {
        assert!(user_request(&Actor::System).is_none());
        assert!(user_request(&Actor::Webhook).is_none());
        assert!(user_request(&Actor::Cli).is_some());
    }
}
