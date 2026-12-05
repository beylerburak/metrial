//! Pure rendering of the mail state into the files Postfix, Dovecot and OpenDKIM read.
//! Every value is validated again here, so a bad row can never inject a line.

use std::{collections::BTreeMap, io, path::Path};

use super::dovecot::Dovecot;
use super::legacy::LegacyHashes;
use super::validate::{
    MAX_TARGETS, sieve_quote, valid_body, valid_local_part, valid_password_hash, valid_selector,
    valid_subject, valid_target,
};
use super::{AutoReply, DomainState, MailState, MailboxState, relay, remote, spam};
use crate::hosting::{valid_domain, validate::invalid};

const HEADER: &str = "# Managed by metrial. Manual changes are overwritten.\n";
/// Answer to mail for a suspended subscription: a temporary failure, so senders retry.
pub const SUSPENDED_REPLY: &str = "4.7.1 Mail for this domain is temporarily suspended";

/// Every rendered file, by name relative to the mail config directory.
pub type Files = BTreeMap<&'static str, String>;

fn check_domain(d: &DomainState) -> io::Result<()> {
    if !valid_domain(&d.name) {
        return Err(invalid("mail domain", &d.name));
    }
    for t in &d.catch_all {
        if !valid_target(t) {
            return Err(invalid("catch-all target", t));
        }
    }
    for m in &d.mailboxes {
        if !valid_local_part(&m.local) {
            return Err(invalid("mailbox", &m.local));
        }
        if !valid_password_hash(&m.password_hash) {
            return Err(invalid("password hash of", &m.local));
        }
        if let Some(h) = &m.legacy_hashes
            && LegacyHashes::decode(h).is_none()
        {
            return Err(invalid("CRAM-MD5/DIGEST-MD5 hashes of", &m.local));
        }
        if m.forward_to.len() > MAX_TARGETS || m.forward_to.iter().any(|t| !valid_target(t)) {
            return Err(invalid("forward targets of", &m.local));
        }
        if let Some(r) = &m.autoreply
            && (!valid_subject(&r.subject) || !valid_body(&r.body))
        {
            return Err(invalid("auto-reply of", &m.local));
        }
    }
    for a in &d.aliases {
        if !valid_local_part(&a.local) {
            return Err(invalid("alias", &a.local));
        }
        if a.targets.is_empty() || a.targets.iter().any(|t| !valid_target(t)) {
            return Err(invalid("alias targets of", &a.local));
        }
    }
    if let Some(dkim) = &d.dkim
        && !valid_selector(&dkim.selector)
    {
        return Err(invalid("DKIM selector", &dkim.selector));
    }
    Ok(())
}

/// The Postfix lookup tables, the Dovecot passwd-file (in the syntax of `dovecot`) and the
/// OpenDKIM tables.
pub fn render(state: &MailState, key_dir: &Path, dovecot: Dovecot) -> io::Result<Files> {
    let mut f: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for name in [
        "domains",
        "mailboxes",
        "aliases",
        "senders",
        "suspended",
        "transport",
        "passwd",
        "dkim-keys",
        "dkim-signing",
        "relay_domains",
        "relay_senders",
        "relay_passwd",
        "relay_tls",
        "senders_remote",
        "proxy-imap",
        "proxy-pop3",
        "proxy-smtp",
        "staging",
        "relay_sender_transport",
        "relay_default",
        "passwd-cram",
        "passwd-digest",
    ] {
        f.insert(name, Vec::new());
    }
    let mut push = |file: &'static str, line: String| f.get_mut(file).unwrap().push(line);
    // Domains whose mail is still on another server are proxied and relayed instead.
    let remote_names = remote::remote_names(state);
    let remote = remote::render(state, &state.domains, dovecot)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    for (file, line) in remote.lines {
        push(file, line);
    }
    let local_names: std::collections::BTreeSet<&str> = state
        .domains
        .iter()
        .filter(|d| d.enabled && !remote_names.contains(d.name.as_str()))
        .map(|d| d.name.as_str())
        .collect();
    // Next hops the sources already configure (their relay TLS and login lines).
    let taken = state
        .sources
        .iter()
        .map(|s| relay::nexthop(&s.host, s.relay_port))
        .collect();
    let relays = relay::render(&state.relays, &remote_names, &local_names, &taken)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    for (file, line) in relays {
        push(file, line);
    }
    for d in state
        .domains
        .iter()
        .filter(|d| d.enabled && !remote_names.contains(d.name.as_str()))
    {
        check_domain(d)?;
        let n = &d.name;
        push("domains", format!("{n} OK"));
        if !d.active {
            push("suspended", format!("{n} 450 {SUSPENDED_REPLY}"));
            push("transport", format!("{n} retry:{SUSPENDED_REPLY}"));
        }
        for m in &d.mailboxes {
            let addr = format!("{}@{n}", m.local);
            push("mailboxes", format!("{addr} {n}/{}/Maildir/", m.local));
            // Identity entry, so a catch-all never swallows mail for a real mailbox. With
            // forwarding it also lists the targets, without the identity when no copy is kept
            // (a mailbox without targets always delivers to itself).
            push("aliases", format!("{addr} {}", mailbox_targets(&addr, m)));
            // Only the mailbox sends as itself: its forward targets do not gain that right.
            push("senders", format!("{addr} {addr}"));
            if d.active {
                let quota = dovecot.quota_field(m.quota_mb);
                let layout = m.layout.fields(dovecot);
                push(
                    "passwd",
                    format!("{addr}:{}::::::{layout}{quota}", m.password_hash),
                );
                // Challenge-response logins of old clients, only while the server offers them.
                if let Some(h) = m.legacy_hashes.as_deref().and_then(LegacyHashes::decode)
                    && state.legacy_auth
                {
                    push("passwd-cram", format!("{addr}:{}", h.cram));
                    push("passwd-digest", format!("{addr}:{}", h.digest));
                }
            }
        }
        for a in &d.aliases {
            let addr = format!("{}@{n}", a.local);
            push("aliases", format!("{addr} {}", a.targets.join(",")));
            // Mailboxes an alias delivers to may send as the alias.
            let logins: Vec<&String> = a
                .targets
                .iter()
                .filter(|t| {
                    t.strip_suffix(&format!("@{n}"))
                        .is_some_and(|l| d.mailboxes.iter().any(|m| m.local == l))
                })
                .collect();
            if !logins.is_empty() {
                let logins: Vec<&str> = logins.iter().map(|s| s.as_str()).collect();
                push("senders", format!("{addr} {}", logins.join(",")));
            }
        }
        if !d.catch_all.is_empty() {
            push("aliases", format!("@{n} {}", d.catch_all.join(",")));
        }
        if let Some(dkim) = &d.dkim {
            let s = &dkim.selector;
            let key = key_dir.join(key_file(n, s));
            push(
                "dkim-keys",
                format!("{s}._domainkey.{n} {n}:{s}:{}", key.display()),
            );
            push("dkim-signing", format!("*@{n} {s}._domainkey.{n}"));
        }
    }
    let mut files: Files = f
        .into_iter()
        .map(|(name, mut lines)| {
            lines.sort();
            let mut out = String::from(HEADER);
            for l in lines {
                out.push_str(&l);
                out.push('\n');
            }
            (name, out)
        })
        .collect();
    // The host name's key signs what no domain key matched: its KeyTable line, and the
    // SigningTable catch-all after every domain line (OpenDKIM takes the first match).
    if let Some((key, sign)) = super::system::dkim_lines(state, key_dir, &local_names) {
        if let Some(key) = key {
            files
                .get_mut("dkim-keys")
                .unwrap()
                .push_str(&format!("{key}\n"));
        }
        files
            .get_mut("dkim-signing")
            .unwrap()
            .push_str(&format!("{sign}\n"));
    }
    let mut hosted: std::collections::BTreeSet<&str> = state
        .domains
        .iter()
        .filter(|d| d.enabled)
        .map(|d| d.name.as_str())
        .collect();
    hosted.extend(remote_names.iter().copied());
    for (name, body) in super::system::render(state, &hosted)? {
        files.insert(name, body);
    }
    files.insert(
        "dovecot-remote.conf",
        format!("{HEADER}{}", remote.dovecot_conf),
    );
    files.insert("dovecot-auth.conf", auth_conf(state.legacy_auth));
    Ok(files)
}

/// Right side of a mailbox's `virtual_alias_maps` line: itself, its forward targets, or both.
fn mailbox_targets(addr: &str, m: &MailboxState) -> String {
    if m.forward_to.is_empty() {
        addr.to_string()
    } else if m.forward_keep_copy {
        format!("{addr},{}", m.forward_to.join(","))
    } else {
        m.forward_to.join(",")
    }
}

/// The login mechanisms Dovecot offers (IMAP, POP3 and SMTP AUTH through Postfix), included
/// after the static `auth_mechanisms = plain login` of `mail-setup.sh`. Plaintext logins stay
/// TLS-only either way. DIGEST-MD5 is not offered even with legacy auth: Outlook picks it as the
/// strongest mechanism and sends the domain as realm, which the stored `address::password` form
/// cannot match, so its logins fail (seen in production after a Plesk move); without it Outlook
/// falls back to CRAM-MD5 or PLAIN. The hashes are still kept and rendered.
pub fn auth_conf(legacy: bool) -> String {
    if legacy {
        format!("{HEADER}auth_mechanisms = plain login cram-md5\n")
    } else {
        format!("{HEADER}auth_mechanisms = plain login\n")
    }
}

/// File name of a domain's DKIM private key.
pub fn key_file(domain: &str, selector: &str) -> String {
    format!("{domain}.{selector}.private")
}

/// A mailbox's before-script: the spam filter (mark, file into the layout's junk folder,
/// `junk`) and the auto-reply (vacation, once a day per sender). `None` when the mailbox needs
/// neither.
pub fn sieve(
    address: &str,
    autoreply: Option<&AutoReply>,
    spam: Option<&spam::Effective>,
    junk: &str,
) -> io::Result<Option<String>> {
    let mut requires: Vec<&'static str> = Vec::new();
    let mut body = String::new();
    if let Some(e) = spam
        && let Some((req, block)) = spam::sieve_block(e, junk)?
    {
        requires.extend(req);
        body.push_str(&block);
    }
    if let Some(r) = autoreply {
        if !valid_subject(&r.subject) || !valid_body(&r.body) {
            return Err(invalid("auto-reply", address));
        }
        let vacation = format!(
            "vacation :days 1 :subject {} :addresses [{}] {};",
            sieve_quote(&r.subject),
            sieve_quote(address),
            sieve_quote(&r.body)
        );
        requires.push("vacation");
        match r.until {
            Some(until) => {
                requires.extend(["date", "relational"]);
                body.push_str(&format!(
                    "if currentdate :value \"le\" \"date\" \"{}\" {{\n  {vacation}\n}}\n",
                    until.format("%Y-%m-%d")
                ));
            }
            None => body.push_str(&format!("{vacation}\n")),
        }
    }
    if body.is_empty() {
        return Ok(None);
    }
    let mut seen: Vec<&str> = Vec::new();
    requires.retain(|r| {
        let new = !seen.contains(r);
        seen.push(r);
        new
    });
    let list: Vec<String> = requires.iter().map(|r| format!("\"{r}\"")).collect();
    Ok(Some(format!(
        "{HEADER}require [{}];\n{body}",
        list.join(", ")
    )))
}

/// Dovecot `local_name` blocks: one certificate per mail host name (SNI).
pub fn dovecot_sni(names: &[String], tls_dir: &Path, dovecot: Dovecot) -> io::Result<String> {
    let mut out = String::from(HEADER);
    for n in names {
        let (crt, key) = (
            tls_dir.join(format!("{n}.crt")),
            tls_dir.join(format!("{n}.key")),
        );
        out.push_str(&dovecot.sni_block(n, &crt, &key)?);
    }
    Ok(out)
}

/// Postfix `tls_server_sni_maps` source (`postmap -F`): name, key file, chain file.
pub fn postfix_sni(names: &[String], tls_dir: &Path) -> io::Result<String> {
    let mut out = String::from(HEADER);
    for n in names {
        if !valid_domain(n) {
            return Err(invalid("mail host", n));
        }
        out.push_str(&format!(
            "{n} {} {}\n",
            tls_dir.join(format!("{n}.key")).display(),
            tls_dir.join(format!("{n}.crt")).display()
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::mail::{AliasState, Dkim, MailboxState};

    const HASH: &str = "{ARGON2ID}$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA";

    fn mailbox(local: &str, quota_mb: i32) -> MailboxState {
        MailboxState {
            local: local.into(),
            password_hash: HASH.into(),
            spam: None,
            quota_mb,
            autoreply: None,
            forward_to: vec![],
            forward_keep_copy: true,
            layout: Default::default(),
            legacy_hashes: None,
        }
    }

    fn domain(name: &str) -> DomainState {
        DomainState {
            name: name.into(),
            enabled: true,
            active: true,
            spam: None,
            catch_all: vec![],
            dkim: Some(Dkim {
                selector: "m1".into(),
            }),
            mailboxes: vec![mailbox("info", 100), mailbox("bob", 0)],
            aliases: vec![AliasState {
                local: "sales".into(),
                targets: vec!["info@a.test".into(), "x@other.test".into()],
            }],
        }
    }

    fn body(f: &Files, name: &str) -> Vec<String> {
        f[name].lines().skip(1).map(String::from).collect()
    }

    #[test]
    fn renders_maps() {
        let mut d = domain("a.test");
        d.catch_all = vec!["info@a.test".into()];
        let state = MailState {
            domains: vec![
                d,
                DomainState {
                    enabled: false,
                    ..domain("off.test")
                },
            ],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        assert_eq!(body(&f, "domains"), ["a.test OK"]);
        assert_eq!(
            body(&f, "mailboxes"),
            [
                "bob@a.test a.test/bob/Maildir/",
                "info@a.test a.test/info/Maildir/"
            ]
        );
        assert_eq!(
            body(&f, "aliases"),
            [
                "@a.test info@a.test",
                "bob@a.test bob@a.test",
                "info@a.test info@a.test",
                "sales@a.test info@a.test,x@other.test"
            ]
        );
        assert!(body(&f, "senders").contains(&"sales@a.test info@a.test".to_string()));
        assert_eq!(
            body(&f, "passwd"),
            [
                format!("bob@a.test:{HASH}::::::userdb_quota_rule=*:storage=0"),
                format!("info@a.test:{HASH}::::::userdb_quota_rule=*:storage=100M"),
            ]
        );
        assert_eq!(
            body(&f, "dkim-keys"),
            ["m1._domainkey.a.test a.test:m1:/k/a.test.m1.private"]
        );
        assert_eq!(body(&f, "dkim-signing"), ["*@a.test m1._domainkey.a.test"]);
        assert!(body(&f, "suspended").is_empty());
        assert!(f["domains"].starts_with("# Managed by metrial"));
    }

    #[test]
    fn mailbox_forwarding() {
        let mut d = domain("a.test");
        d.mailboxes = vec![
            // Copy kept: itself first, then the targets.
            MailboxState {
                forward_to: vec!["x@other.test".into(), "bob@a.test".into()],
                ..mailbox("info", 100)
            },
            // No copy: only the targets.
            MailboxState {
                forward_to: vec!["y@other.test".into()],
                forward_keep_copy: false,
                ..mailbox("sales", 100)
            },
            // No copy but no targets: never drop mail, deliver to itself.
            MailboxState {
                forward_keep_copy: false,
                ..mailbox("bob", 100)
            },
        ];
        d.aliases.clear();
        d.catch_all.clear();
        let state = MailState {
            domains: vec![d],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        assert_eq!(
            body(&f, "aliases"),
            [
                "bob@a.test bob@a.test",
                "info@a.test info@a.test,x@other.test,bob@a.test",
                "sales@a.test y@other.test"
            ]
        );
        // Forwarding does not change who may send as whom, nor where mail is stored.
        assert_eq!(
            body(&f, "senders"),
            [
                "bob@a.test bob@a.test",
                "info@a.test info@a.test",
                "sales@a.test sales@a.test"
            ]
        );
        assert_eq!(body(&f, "mailboxes").len(), 3);
        assert_eq!(body(&f, "passwd").len(), 3);
    }

    #[test]
    fn forward_targets_are_validated() {
        for bad in [
            "not-an-address",
            "a@b.test\nevil@c.test",
            "a@b.test,c@d.test",
        ] {
            let mut d = domain("a.test");
            d.mailboxes[0].forward_to = vec![bad.into()];
            let state = MailState {
                domains: vec![d],
                ..Default::default()
            };
            assert!(
                render(&state, Path::new("/k"), Dovecot::V23).is_err(),
                "{bad}"
            );
        }
        let mut d = domain("a.test");
        d.mailboxes[0].forward_to = (0..=MAX_TARGETS).map(|i| format!("u{i}@x.test")).collect();
        let state = MailState {
            domains: vec![d],
            ..Default::default()
        };
        assert!(render(&state, Path::new("/k"), Dovecot::V23).is_err());
    }

    #[test]
    fn passwd_quota_follows_dovecot_generation() {
        let state = MailState {
            domains: vec![domain("a.test")],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V24).unwrap();
        assert_eq!(
            body(&f, "passwd"),
            [
                format!("bob@a.test:{HASH}::::::userdb_quota_storage_size=0"),
                format!("info@a.test:{HASH}::::::userdb_quota_storage_size=100M"),
            ]
        );
        // The Postfix and OpenDKIM files do not depend on Dovecot.
        let v23 = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        for name in ["domains", "mailboxes", "aliases", "senders", "dkim-keys"] {
            assert_eq!(f[name], v23[name], "{name}");
        }
    }

    #[test]
    fn suspended_domains_defer_and_cannot_log_in() {
        let state = MailState {
            domains: vec![DomainState {
                active: false,
                ..domain("a.test")
            }],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        assert_eq!(body(&f, "domains"), ["a.test OK"]);
        assert_eq!(
            body(&f, "suspended"),
            [format!("a.test 450 {SUSPENDED_REPLY}")]
        );
        assert_eq!(
            body(&f, "transport"),
            [format!("a.test retry:{SUSPENDED_REPLY}")]
        );
        assert!(body(&f, "passwd").is_empty());
    }

    #[test]
    fn refuses_bad_rows() {
        let mut d = domain("a.test");
        d.mailboxes[0].local = "a\nb".into();
        let state = MailState {
            domains: vec![d],
            ..Default::default()
        };
        assert!(render(&state, Path::new("/k"), Dovecot::V23).is_err());
        let mut d = domain("a.test");
        d.aliases[0].targets = vec!["x y@a.test".into()];
        assert!(
            render(
                &MailState {
                    domains: vec![d],
                    ..Default::default()
                },
                Path::new("/k"),
                Dovecot::V23
            )
            .is_err()
        );
        let mut d = domain("a.test");
        d.mailboxes[0].password_hash = "{PLAIN}x".into();
        assert!(
            render(
                &MailState {
                    domains: vec![d],
                    ..Default::default()
                },
                Path::new("/k"),
                Dovecot::V23
            )
            .is_err()
        );
    }

    #[test]
    fn plesk_layout_and_legacy_logins() {
        use crate::hosting::mail::{Layout, legacy};
        let mut d = domain("a.test");
        d.mailboxes[0].layout = Layout::Plesk;
        d.mailboxes[0].legacy_hashes = Some(legacy::hashes("info@a.test", "pw").encode());
        let mut state = MailState {
            domains: vec![d],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V24).unwrap();
        let info = body(&f, "passwd")
            .into_iter()
            .find(|l| l.starts_with("info@"))
            .unwrap();
        assert!(
            info.ends_with("::::::userdb_namespace/inbox/prefix=INBOX. userdb_namespace/inbox/separator=. userdb_pop3_uidl_format=UID%%{uid}-%%{uidvalidity} userdb_namespace/inbox/mailbox/Junk/auto=no userdb_namespace/inbox/mailbox/Spam/auto=create userdb_namespace/inbox/mailbox/Drafts/auto=create userdb_namespace/inbox/mailbox/Trash/auto=create userdb_quota_storage_size=100M"),
            "{info}"
        );
        // Not offered: no hashes rendered, plain mechanisms only.
        assert!(body(&f, "passwd-cram").is_empty());
        assert!(f["dovecot-auth.conf"].ends_with("auth_mechanisms = plain login\n"));
        state.legacy_auth = true;
        let f = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        assert_eq!(body(&f, "passwd-cram").len(), 1);
        assert!(body(&f, "passwd-cram")[0].starts_with("info@a.test:{CRAM-MD5}"));
        assert!(body(&f, "passwd-digest")[0].starts_with("info@a.test:{DIGEST-MD5}"));
        assert!(f["dovecot-auth.conf"].ends_with("auth_mechanisms = plain login cram-md5\n"));
        assert!(body(&f, "passwd")[1].contains("userdb_pop3_uidl_format=UID%%u-%%v "));
        // Suspended: no logins of any kind.
        state.domains[0].active = false;
        let f = render(&state, Path::new("/k"), Dovecot::V23).unwrap();
        assert!(body(&f, "passwd-cram").is_empty());
        // A broken stored value never reaches a file.
        state.domains[0].active = true;
        state.domains[0].mailboxes[0].legacy_hashes = Some("{CRAM-MD5}x:y".into());
        assert!(render(&state, Path::new("/k"), Dovecot::V23).is_err());
    }

    #[test]
    fn relays_render_next_to_local_domains() {
        use crate::hosting::mail::{
            relay::{RelayState, RelayTls},
            remote::RelayLogin,
        };
        let state = MailState {
            domains: vec![domain("a.test")],
            relays: vec![RelayState {
                id: 1,
                host: "smtp-relay.brevo.com".into(),
                port: 587,
                tls: RelayTls::Encrypt,
                login: Some(RelayLogin {
                    user: "u@x.test".into(),
                    password: "key".into(),
                }),
                // A hosted domain is never routed away.
                recipients: vec!["hotmail.com".into(), "a.test".into()],
                senders: vec!["a.test".into()],
                default: false,
            }],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V24).unwrap();
        assert_eq!(
            body(&f, "transport"),
            ["hotmail.com smtp:[smtp-relay.brevo.com]:587"]
        );
        assert_eq!(
            body(&f, "relay_sender_transport"),
            ["@a.test smtp:[smtp-relay.brevo.com]:587"]
        );
        assert_eq!(
            body(&f, "relay_passwd"),
            ["[smtp-relay.brevo.com]:587 u@x.test:key"]
        );
        assert!(body(&f, "relay_default").is_empty());
    }

    #[test]
    fn remote_domains_leave_the_local_files() {
        use crate::hosting::mail::remote::{RelayTls, RemoteDomainState, SourceState, Tls};
        let state = MailState {
            spam: None,
            domains: vec![domain("a.test"), domain("old.test")],
            sources: vec![SourceState {
                id: 1,
                host: "192.0.2.1".into(),
                imap_port: 143,
                imap_tls: Tls::Starttls,
                pop3_port: 110,
                pop3_tls: Tls::Starttls,
                smtp_port: 25,
                relay_port: 25,
                relay_tls: RelayTls::May,
                relay_login: None,
                verify_cert: false,
            }],
            remote: vec![RemoteDomainState {
                name: "old.test".into(),
                source: 1,
                hold: false,
            }],
            ..Default::default()
        };
        let f = render(&state, Path::new("/k"), Dovecot::V24).unwrap();
        assert_eq!(body(&f, "domains"), ["a.test OK"]);
        assert!(body(&f, "passwd").iter().all(|l| !l.contains("old.test")));
        assert!(
            body(&f, "mailboxes")
                .iter()
                .all(|l| !l.contains("old.test"))
        );
        assert!(
            body(&f, "dkim-signing")
                .iter()
                .all(|l| !l.contains("old.test"))
        );
        assert_eq!(body(&f, "relay_domains"), ["old.test OK"]);
        assert_eq!(body(&f, "transport"), ["old.test smtp:[192.0.2.1]:25"]);
        assert_eq!(
            body(&f, "staging"),
            ["bob@old.test:::::::", "info@old.test:::::::"]
        );
        assert!(body(&f, "relay_passwd").is_empty());
        assert!(f["dovecot-remote.conf"].contains("passdb remote-1 {"));
        // Without remote domains the extra files are empty.
        let plain = render(
            &MailState {
                domains: vec![domain("a.test")],
                ..Default::default()
            },
            Path::new("/k"),
            Dovecot::V24,
        )
        .unwrap();
        assert!(body(&plain, "relay_domains").is_empty());
        assert!(body(&plain, "dovecot-remote.conf").is_empty());
    }

    #[test]
    fn sieve_vacation() {
        let r = AutoReply {
            subject: "Away \"now\"".into(),
            body: "Back soon.\nBye".into(),
            until: None,
        };
        let s = sieve("info@a.test", Some(&r), None, "Junk")
            .unwrap()
            .unwrap();
        assert!(s.contains("require [\"vacation\"];"));
        assert!(s.contains(
            "vacation :days 1 :subject \"Away \\\"now\\\"\" :addresses [\"info@a.test\"] \"Back soon.\nBye\";"
        ));
        let until = AutoReply {
            until: chrono::NaiveDate::from_ymd_opt(2026, 12, 1),
            ..r
        };
        let s = sieve("info@a.test", Some(&until), None, "Junk")
            .unwrap()
            .unwrap();
        assert!(s.contains("if currentdate :value \"le\" \"date\" \"2026-12-01\""));
        assert!(sieve("info@a.test", None, None, "Junk").unwrap().is_none());
        // Spam first (it stops before the auto-reply answers a spammer), one require list.
        let e = spam::effective(&spam::SpamDefaults::default(), None, None);
        let s = sieve("info@a.test", Some(&until), Some(&e), "Junk")
            .unwrap()
            .unwrap();
        assert!(s.contains("require [\"editheader\", \"relational\", \"comparator-i;ascii-numeric\", \"envelope\", \"fileinto\", \"mailbox\", \"vacation\", \"date\"];"), "{s}");
        assert!(s.find("fileinto :create \"Junk\"").unwrap() < s.find("vacation :days").unwrap());
    }

    #[test]
    fn sni_files() {
        let names = vec!["mail.a.test".to_string()];
        let d = dovecot_sni(&names, Path::new("/t"), Dovecot::V23).unwrap();
        assert!(d.contains("local_name mail.a.test {\n  ssl_cert = </t/mail.a.test.crt\n"));
        let d = dovecot_sni(&names, Path::new("/t"), Dovecot::V24).unwrap();
        assert!(d.contains(
            "local_name mail.a.test {\n  ssl_server_cert_file = /t/mail.a.test.crt\n  ssl_server_key_file = /t/mail.a.test.key\n}"
        ));
        let p = postfix_sni(&names, Path::new("/t")).unwrap();
        assert!(p.ends_with("mail.a.test /t/mail.a.test.key /t/mail.a.test.crt\n"));
        assert!(dovecot_sni(&["bad name".into()], Path::new("/t"), Dovecot::V24).is_err());
    }
}
